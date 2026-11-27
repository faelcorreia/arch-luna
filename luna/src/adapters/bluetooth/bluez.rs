//! BlueZ over D-Bus (zbus, blocking): the `Bluez` the owner uses. The main connection serves the pairing agent and
//! registers it with BlueZ on the first read that finds an adapter; a job's connection (`worker`) limits each of its
//! calls with its own time (`method_timeout`). A read is `GetManagedObjects`, parsed by `parse` (pure over the
//! values). The proxies are in `proxies.rs`; the agent in `agent.rs`; the rules in `classify.rs`.

use super::agent::{self, Link};
use super::classify::{address_of_path, classify, path_of_address};
use super::proxies::*;
use super::Bluez;
use crate::core::{BtDevice, BtSnapshot};
use std::collections::HashMap;
use std::time::Duration;
use zbus::blocking::connection::Builder;
use zbus::blocking::Connection;
use zbus::zvariant::{ObjectPath, OwnedValue};

const ADAPTER_IFACE: &str = "org.bluez.Adapter1";
const DEVICE_IFACE: &str = "org.bluez.Device1";
const BATTERY_IFACE: &str = "org.bluez.Battery1";
/// The time limit of the calls on the main connection (reads, search, forget). Jobs set their own.
const MAIN_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Dbus {
    conn: Connection,
    /// The main connection: it serves the agent, and only it registers the agent.
    main: bool,
    /// The unique name of the BlueZ that has the agent. A restart of BlueZ is a new owner, and its agents are gone, so
    /// the agent is registered again when the owner is not this one (`ensure_agent`).
    agent_owner: Option<String>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Dbus {
    /// The main connection on the system bus, with the pairing agent served on it.
    pub fn system(link: Link) -> Result<Dbus, String> {
        let conn = Builder::system().map_err(err)?.method_timeout(MAIN_TIMEOUT).build().map_err(err)?;
        agent::export(&conn, link)?;
        Ok(Dbus { conn, main: true, agent_owner: None })
    }

    /// A connection for one job on the system bus; each of its calls waits at most `timeout`.
    pub fn worker(timeout: Duration) -> Result<Dbus, String> {
        let conn = Builder::system().map_err(err)?.method_timeout(timeout).build().map_err(err)?;
        Ok(Dbus { conn, main: false, agent_owner: None })
    }

    /// A main connection on a given bus (tests use a session bus with the fake BlueZ).
    #[cfg(test)]
    pub fn on(conn: Connection, link: Link) -> Result<Dbus, String> {
        agent::export(&conn, link)?;
        Ok(Dbus { conn, main: true, agent_owner: None })
    }

    /// A job's connection on a given bus.
    #[cfg(test)]
    pub fn job_on(conn: Connection) -> Dbus {
        Dbus { conn, main: false, agent_owner: None }
    }

    fn objects(&self) -> Result<Objects, String> {
        let manager = ObjectManagerProxyBlocking::new(&self.conn).map_err(err)?;
        manager.get_managed_objects().map_err(err)
    }

    /// The first adapter's path. Without an adapter, an error (the job or the read then has nothing to do).
    fn adapter_path(&self) -> Result<String, String> {
        find_adapter(&self.objects()?).ok_or_else(|| "no Bluetooth adapter".to_string())
    }

    fn adapter(&self) -> Result<AdapterProxyBlocking<'_>, String> {
        let path = OwnedObjectPath::try_from(self.adapter_path()?).map_err(err)?;
        AdapterProxyBlocking::builder(&self.conn).path(path).map_err(err)?.build().map_err(err)
    }

    fn device(&self, address: &str) -> Result<DeviceProxyBlocking<'_>, String> {
        let path = OwnedObjectPath::try_from(path_of_address(&self.adapter_path()?, address)).map_err(err)?;
        DeviceProxyBlocking::builder(&self.conn).path(path).map_err(err)?.build().map_err(err)
    }

    /// The unique name that owns `org.bluez` now (None when no BlueZ is on the bus).
    fn bluez_owner(&self) -> Option<String> {
        let dbus = zbus::blocking::fdo::DBusProxy::new(&self.conn).ok()?;
        let name = zbus::names::BusName::try_from("org.bluez").ok()?;
        dbus.get_name_owner(name).ok().map(|owner| owner.to_string())
    }

    /// Makes sure the agent is registered with the BlueZ that runs now. The agent is kept per owner: when the owner
    /// is another BlueZ (a restart), or none is there, it is registered again on the next read.
    fn ensure_agent(&mut self) {
        let owner = self.bluez_owner();
        if owner.is_none() {
            self.agent_owner = None;
            return;
        }
        if owner == self.agent_owner {
            return;
        }
        match self.register_agent() {
            Ok(()) => self.agent_owner = owner,
            Err(e) => {
                eprintln!("luna: bluetooth agent: {e}");
                self.agent_owner = None;
            }
        }
    }

    /// Registers the agent with BlueZ as the default one, for `KeyboardDisplay` pairings. Already registered is fine.
    fn register_agent(&self) -> Result<(), String> {
        let manager = AgentManagerProxyBlocking::new(&self.conn).map_err(err)?;
        let path = ObjectPath::try_from(agent::AGENT_PATH).map_err(err)?;
        match manager.register_agent(path.clone(), "KeyboardDisplay") {
            Ok(()) => {}
            Err(e) if e.to_string().contains("AlreadyExists") => {}
            Err(e) => return Err(err(e)),
        }
        manager.request_default_agent(path).map_err(err)
    }
}

impl Bluez for Dbus {
    fn snapshot(&mut self) -> Result<BtSnapshot, String> {
        // Without BlueZ on the bus (no adapter, or no service), the owner reports the quiet state.
        let objects = match self.objects() {
            Ok(objects) => objects,
            Err(e) => {
                eprintln!("luna: bluetooth: {e}");
                // No BlueZ answers: whatever comes back has a new agent to register.
                self.agent_owner = None;
                return Ok(BtSnapshot::default());
            }
        };
        let mut snapshot = parse(&objects);
        if snapshot.adapter {
            if !snapshot.powered {
                // Luna powers the adapter (it used to be `bluetoothctl power on` in moon-session).
                match self.adapter().and_then(|a| a.set_powered(true).map_err(err)) {
                    Ok(()) => snapshot.powered = true,
                    Err(e) => eprintln!("luna: bluetooth power on: {e}"),
                }
            }
            if self.main {
                self.ensure_agent();
            }
        }
        Ok(snapshot)
    }

    fn restart(&mut self) -> Result<(), String> {
        let manager = SystemdManagerProxyBlocking::new(&self.conn).map_err(err)?;
        manager.restart_unit("bluetooth.service", "replace").map(|_| ()).map_err(err)
    }

    fn set_discovery(&mut self, on: bool) -> Result<(), String> {
        let adapter = self.adapter()?;
        if on {
            adapter.start_discovery().map_err(err)
        } else {
            adapter.stop_discovery().map_err(err)
        }
    }

    fn connect(&mut self, address: &str) -> Result<(), String> {
        self.device(address)?.connect().map_err(err)
    }

    fn disconnect(&mut self, address: &str) -> Result<(), String> {
        self.device(address)?.disconnect().map_err(err)
    }

    /// Pair, then trust (so it connects again on its own), then connect. A failed trust or connect after a good
    /// pairing is logged only: the device is paired, and the next read shows whether it is connected.
    fn pair(&mut self, address: &str) -> Result<(), String> {
        let device = self.device(address)?;
        device.pair().map_err(err)?;
        if let Err(e) = device.set_trusted(true) {
            eprintln!("luna: bluetooth trust: {e}");
        }
        if let Err(e) = device.connect() {
            eprintln!("luna: bluetooth connect after pairing: {e}");
        }
        Ok(())
    }

    fn forget(&mut self, address: &str) -> Result<(), String> {
        let adapter = self.adapter()?;
        let path = path_of_address(&self.adapter_path()?, address);
        let path = ObjectPath::try_from(path.as_str()).map_err(err)?;
        adapter.remove_device(path).map_err(err)
    }

    fn cancel_pair(&mut self, address: &str) -> Result<(), String> {
        self.device(address)?.cancel_pairing().map_err(err)
    }
}

/// The path of the first object with an adapter interface.
pub(super) fn find_adapter(objects: &Objects) -> Option<String> {
    objects.iter().find(|(_, ifaces)| ifaces.contains_key(ADAPTER_IFACE)).map(|(path, _)| path.as_str().to_string())
}

/// The snapshot of a read: the first adapter, its devices (those under its path), sorted by address. Pure.
pub(super) fn parse(objects: &Objects) -> BtSnapshot {
    let Some((adapter, ifaces)) = objects.iter().find(|(_, ifaces)| ifaces.contains_key(ADAPTER_IFACE)) else {
        return BtSnapshot::default();
    };
    let props = &ifaces[ADAPTER_IFACE];
    let prefix = format!("{}/", adapter.as_str());
    let mut devices: Vec<BtDevice> = objects
        .iter()
        .filter(|(path, _)| path.as_str().starts_with(&prefix))
        .filter_map(|(path, ifaces)| {
            let props = ifaces.get(DEVICE_IFACE)?;
            let address = get::<String>(props, "Address").or_else(|| address_of_path(path.as_str()))?;
            let icon = get::<String>(props, "Icon").unwrap_or_default();
            let name = get::<String>(props, "Name").unwrap_or_default();
            let uuids: Vec<String> = get(props, "UUIDs").unwrap_or_default();
            Some(BtDevice {
                address,
                kind: classify(&icon, get::<u32>(props, "Class"), get::<u16>(props, "Appearance"), &uuids, &name),
                name,
                paired: get::<bool>(props, "Paired").unwrap_or(false),
                trusted: get::<bool>(props, "Trusted").unwrap_or(false),
                connected: get::<bool>(props, "Connected").unwrap_or(false),
                battery: ifaces.get(BATTERY_IFACE).and_then(|b| get::<u8>(b, "Percentage")),
                rssi: get::<i16>(props, "RSSI"),
            })
        })
        .collect();
    devices.sort_by(|a, b| a.address.cmp(&b.address));
    BtSnapshot {
        adapter: true,
        powered: get::<bool>(props, "Powered").unwrap_or(false),
        discovering: get::<bool>(props, "Discovering").unwrap_or(false),
        devices,
    }
}

/// One property, if it is there and of the type asked.
fn get<T: TryFrom<OwnedValue>>(props: &HashMap<String, OwnedValue>, key: &str) -> Option<T> {
    props.get(key)?.try_clone().ok()?.try_into().ok()
}

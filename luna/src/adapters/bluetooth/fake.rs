//! Fake BlueZ on a bus (test only): `org.bluez` on the session bus with the adapter `hci0`, its devices (each with
//! `Device1` and `Battery1`), the `ObjectManager` and `AgentManager1`. `Pair` calls the registered agent back, as
//! BlueZ does: a confirmation (`RequestConfirmation`), a passkey shown (`DisplayPasskey`), or it fails before the
//! agent (the device is not in range). Each device's `PairMode` says which. Run the tests under `dbus-run-session`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use zbus::blocking::connection::Builder;
use zbus::blocking::Connection;
use zbus::message::Header;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

mod device;
use device::{BatteryIface, DeviceIface};

pub const BLUEZ: &str = "org.bluez";
pub const ADAPTER: &str = "/org/bluez/hci0";
const AGENT_MANAGER: &str = "/org/bluez";
/// The code a confirmation shows, and the passkey a device shows for typing.
pub const CONFIRM_CODE: u32 = 123456;
pub const PASSKEY: u32 = 654321;
/// Serial lock: the fake takes the session's name, so tests that use it run one at a time.
pub static SERIAL: Mutex<()> = Mutex::new(());

/// How a device answers a pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairMode {
    /// BlueZ asks the agent to confirm the code.
    Confirm,
    /// BlueZ tells the agent a passkey to type on the device.
    Passkey,
    /// Like `Confirm`; the test answers no.
    Reject,
    /// The device is not in pairing mode: the pairing fails before the agent is asked.
    NotInRange,
    /// A legacy keyboard: BlueZ asks the agent for a PIN, and the agent's code is recorded as `pin N`.
    TypePin,
    /// A legacy controller: BlueZ asks the agent for a passkey, recorded as `passkey N`.
    TypePasskey,
}

#[derive(Debug, Clone)]
pub struct FakeDev {
    pub address: String,
    /// Empty: the device sent no name.
    pub name: String,
    pub icon: &'static str,
    pub class: u32,
    pub appearance: Option<u16>,
    pub battery: Option<u8>,
    /// Seen only during a search (and then with `rssi`).
    pub near: bool,
    pub rssi: i16,
    pub pair: PairMode,
    pub paired: bool,
    pub trusted: bool,
    pub connected: bool,
}

pub struct State {
    pub adapter: bool,
    pub powered: bool,
    pub discovering: bool,
    pub devices: Vec<FakeDev>,
    /// The agent BlueZ calls: its unique name and its path (`RegisterAgent`).
    pub agent: Option<(String, String)>,
    /// What BlueZ did, in order: "pair AA", "connect AA", "agent RequestConfirmation AA", and so on.
    pub log: Vec<String>,
    pub conn: Option<Connection>,
}

pub type Shared = Arc<Mutex<State>>;

fn dev(address: &str, name: &str, icon: &'static str, class: u32) -> FakeDev {
    FakeDev {
        address: address.into(),
        name: name.into(),
        icon,
        class,
        appearance: None,
        battery: None,
        near: false,
        rssi: -70,
        pair: PairMode::Confirm,
        paired: false,
        trusted: false,
        connected: false,
    }
}

/// An adapter with: a paired controller (with battery), a paired and connected controller, a paired keyboard, a
/// headset in range (confirmation), a speaker in range (passkey), a device with no name in range (rejects), and a
/// device that is not in pairing mode, and two legacy devices in range (a PIN keyboard, a passkey controller).
pub fn seeded() -> Shared {
    let mut xbox = dev("00:11:22:33:44:01", "Xbox", "input-gaming", 0x002508);
    xbox.paired = true;
    xbox.trusted = true;
    xbox.battery = Some(80);
    let mut pad = dev("00:11:22:33:44:02", "DualSense", "input-gaming", 0x002508);
    pad.paired = true;
    pad.trusted = true;
    pad.connected = true;
    pad.battery = Some(55);
    let mut keys = dev("00:11:22:33:44:06", "Teclado K", "input-keyboard", 0x002540);
    keys.paired = true;
    keys.trusted = true;
    let mut fone = dev("00:11:22:33:44:03", "Fone Sony", "audio-headset", 0x240404);
    fone.near = true;
    fone.rssi = -55;
    let mut speaker = dev("00:11:22:33:44:04", "Caixa JBL", "audio-card", 0x240414);
    speaker.near = true;
    speaker.rssi = -70;
    speaker.pair = PairMode::Passkey;
    let mut unnamed = dev("00:11:22:33:44:05", "", "", 0);
    unnamed.near = true;
    unnamed.rssi = -85;
    unnamed.pair = PairMode::Reject;
    let mut far = dev("00:11:22:33:44:07", "Velho", "", 0);
    far.near = true;
    far.rssi = -60;
    far.pair = PairMode::NotInRange;
    let mut legacy_keys = dev("00:11:22:33:44:08", "Teclado antigo", "input-keyboard", 0x002540);
    legacy_keys.near = true;
    legacy_keys.rssi = -65;
    legacy_keys.pair = PairMode::TypePin;
    let mut legacy_pad = dev("00:11:22:33:44:09", "Controle antigo", "input-gaming", 0x002508);
    legacy_pad.near = true;
    legacy_pad.rssi = -75;
    legacy_pad.pair = PairMode::TypePasskey;
    // A controller that comes into range during a search (item 14): not seen until its `near` is set.
    let appearing = dev("00:11:22:33:44:0A", "Wireless Controller", "input-gaming", 0x002508);
    Arc::new(Mutex::new(State {
        adapter: true,
        powered: true,
        discovering: false,
        devices: vec![xbox, pad, keys, fone, speaker, unnamed, far, legacy_keys, legacy_pad, appearing],
        agent: None,
        log: Vec::new(),
        conn: None,
    }))
}

/// No adapter: BlueZ runs with no `hci0`, so the object list is empty.
pub fn without_adapter() -> Shared {
    let state = seeded();
    state.lock().unwrap().adapter = false;
    state
}

/// Serves the fake on the session bus. The returned connection keeps it up while it lives. The name is claimed
/// again for a while if the previous fake has not released it yet. A new BlueZ has no agent registered (a restart
/// drops it), so `agent` is cleared here.
pub fn serve(state: Shared) -> Result<Connection, zbus::Error> {
    state.lock().unwrap().agent = None;
    let mut last = None;
    for _ in 0..40 {
        match build(state.clone()) {
            Ok(conn) => {
                // The agent is called over a connection of its own: a handler that waits on a call over the
                // connection it serves would block that connection's reply.
                let client = Connection::session()?;
                state.lock().unwrap().conn = Some(client);
                return Ok(conn);
            }
            Err(e) => {
                last = Some(e);
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
    Err(last.expect("at least one attempt"))
}

fn build(state: Shared) -> Result<Connection, zbus::Error> {
    let addresses: Vec<String> = state.lock().map(|s| s.devices.iter().map(|d| d.address.clone()).collect()).unwrap_or_default();
    let mut builder = Builder::session()?
        .name(BLUEZ)?
        .serve_at("/", Manager(state.clone()))?
        .serve_at(ADAPTER, AdapterIface(state.clone()))?
        .serve_at(AGENT_MANAGER, AgentManagerIface(state.clone()))?;
    for address in addresses {
        let path = device_path(&address);
        builder = builder
            .serve_at(path.clone(), DeviceIface { state: state.clone(), address: address.clone() })?
            .serve_at(path, BatteryIface { state: state.clone(), address })?;
    }
    builder.build()
}

pub fn device_path(address: &str) -> String {
    format!("{ADAPTER}/dev_{}", address.replace(':', "_"))
}

pub(super) fn owned(v: impl Into<Value<'static>>) -> OwnedValue {
    OwnedValue::try_from(v.into()).expect("a value without handles")
}

/// The properties of a device as BlueZ's `GetManagedObjects` lists them.
fn device_props(d: &FakeDev, discovering: bool) -> HashMap<String, OwnedValue> {
    let mut props = HashMap::from([
        ("Address".to_string(), owned(d.address.clone())),
        ("Icon".to_string(), owned(d.icon)),
        ("Class".to_string(), owned(d.class)),
        ("Paired".to_string(), owned(d.paired)),
        ("Trusted".to_string(), owned(d.trusted)),
        ("Connected".to_string(), owned(d.connected)),
    ]);
    if !d.name.is_empty() {
        props.insert("Name".into(), owned(d.name.clone()));
    }
    if let Some(a) = d.appearance {
        props.insert("Appearance".into(), owned(a));
    }
    if d.near && discovering {
        props.insert("RSSI".into(), owned(d.rssi));
    }
    props
}

pub(super) fn find_mut<'a>(s: &'a mut State, address: &str) -> Option<&'a mut FakeDev> {
    s.devices.iter_mut().find(|d| d.address == address)
}

struct Manager(Shared);

#[zbus::interface(name = "org.freedesktop.DBus.ObjectManager")]
impl Manager {
    fn get_managed_objects(&self) -> HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>> {
        let mut out = HashMap::new();
        let Ok(s) = self.0.lock() else { return out };
        if !s.adapter {
            return out;
        }
        let adapter = HashMap::from([
            ("Powered".to_string(), owned(s.powered)),
            ("Discovering".to_string(), owned(s.discovering)),
            ("Address".to_string(), owned("00:11:22:33:44:00")),
        ]);
        out.insert(path(ADAPTER), HashMap::from([("org.bluez.Adapter1".to_string(), adapter)]));
        for d in &s.devices {
            // Paired devices are always known; the others only while a search sees them.
            if !(d.paired || (d.near && s.discovering)) {
                continue;
            }
            let mut ifaces = HashMap::from([("org.bluez.Device1".to_string(), device_props(d, s.discovering))]);
            if let Some(p) = d.battery {
                ifaces.insert("org.bluez.Battery1".to_string(), HashMap::from([("Percentage".to_string(), owned(p))]));
            }
            out.insert(path(&device_path(&d.address)), ifaces);
        }
        out
    }
}

fn path(p: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(p.to_string()).expect("valid object path")
}

struct AdapterIface(Shared);

#[zbus::interface(name = "org.bluez.Adapter1")]
impl AdapterIface {
    fn start_discovery(&self) -> zbus::fdo::Result<()> {
        let mut s = self.0.lock().map_err(|_| zbus::fdo::Error::Failed("poisoned".into()))?;
        if !s.adapter {
            return Err(zbus::fdo::Error::Failed("org.bluez.Error.NotReady".into()));
        }
        s.discovering = true;
        s.log.push("discovery on".into());
        Ok(())
    }

    fn stop_discovery(&self) -> zbus::fdo::Result<()> {
        let mut s = self.0.lock().map_err(|_| zbus::fdo::Error::Failed("poisoned".into()))?;
        s.discovering = false;
        s.log.push("discovery off".into());
        Ok(())
    }

    /// Removes the pairing: the device is not paired, trusted or connected any more.
    fn remove_device(&self, device: ObjectPath<'_>) -> zbus::fdo::Result<()> {
        let mut s = self.0.lock().map_err(|_| zbus::fdo::Error::Failed("poisoned".into()))?;
        let address = device.as_str().rsplit("dev_").next().unwrap_or("").replace('_', ":");
        let Some(d) = find_mut(&mut s, &address) else {
            return Err(zbus::fdo::Error::Failed("org.bluez.Error.DoesNotExist".into()));
        };
        d.paired = false;
        d.trusted = false;
        d.connected = false;
        s.log.push(format!("forget {address}"));
        Ok(())
    }

    #[zbus(property)]
    fn powered(&self) -> bool {
        self.0.lock().map(|s| s.powered).unwrap_or(false)
    }

    #[zbus(property)]
    fn set_powered(&self, value: bool) {
        if let Ok(mut s) = self.0.lock() {
            s.powered = value;
        }
    }
}

struct AgentManagerIface(Shared);

#[zbus::interface(name = "org.bluez.AgentManager1")]
impl AgentManagerIface {
    fn register_agent(&self, #[zbus(header)] header: Header<'_>, agent: ObjectPath<'_>, _capability: &str) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(|s| s.to_string()).ok_or(zbus::fdo::Error::Failed("no sender".into()))?;
        let mut s = self.0.lock().map_err(|_| zbus::fdo::Error::Failed("poisoned".into()))?;
        if s.agent.is_some() {
            return Err(zbus::fdo::Error::Failed("org.bluez.Error.AlreadyExists".into()));
        }
        s.agent = Some((sender, agent.to_string()));
        Ok(())
    }

    fn request_default_agent(&self, agent: ObjectPath<'_>) -> zbus::fdo::Result<()> {
        let s = self.0.lock().map_err(|_| zbus::fdo::Error::Failed("poisoned".into()))?;
        match &s.agent {
            Some((_, path)) if path == agent.as_str() => Ok(()),
            _ => Err(zbus::fdo::Error::Failed("org.bluez.Error.DoesNotExist".into())),
        }
    }
}

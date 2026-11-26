//! Fake NetworkManager on a bus (test only): a zbus `ObjectServer` with the root, the Wi-Fi device, four access
//! points, the saved profiles and the active connections, as NetworkManager lays them out. It accepts the PSK
//! `FAKE_PSK` and records every connect attempt (SSID, password, hidden) so the tests can check what was sent.
//! Run the tests under `dbus-run-session` (`dbus_tests.rs`, and `serve_for_screenshots` for `shot.sh`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use zbus::blocking::connection::Builder;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

mod ip;

pub(super) const NM: &str = "org.freedesktop.NetworkManager";
const MANAGER: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "/org/freedesktop/NetworkManager/Devices/1";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
pub(super) const PROFILE_PREFIX: &str = "/org/freedesktop/NetworkManager/Settings/";
pub(super) const ACTIVE_PREFIX: &str = "/org/freedesktop/NetworkManager/ActiveConnection/";
const AP_PREFIX: &str = "/org/freedesktop/NetworkManager/AccessPoint/";
/// The only password the fake accepts for a secured network.
pub const FAKE_PSK: &str = "12345678";
/// Profile and active connection slots (objects registered up front).
pub(super) const SLOTS: usize = 8;

/// One access point: SSID, strength and the NM flags (privacy, WPA, RSN).
#[derive(Clone)]
pub(super) struct Ap {
    pub(super) ssid: String,
    pub(super) strength: u8,
    pub(super) flags: u32,
    pub(super) wpa: u32,
    pub(super) rsn: u32,
}

/// A profile as NetworkManager keeps it: the settings (no secret) and the password it was made with.
#[derive(Clone)]
pub(super) struct Profile {
    pub(super) ssid: String,
    pub(super) dict: HashMap<String, HashMap<String, OwnedValue>>,
    pub(super) psk: Option<String>,
}

/// One connect attempt as the fake received it (`key_mgmt` from the dictionary, empty for an open network).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub ssid: String,
    pub psk: Option<String>,
    pub hidden: bool,
    pub key_mgmt: String,
}

pub struct State {
    pub(super) aps: Vec<Ap>,
    pub(super) profiles: Vec<Option<Profile>>,
    /// Active connections: the SSID, and whether it is activated (state 2) or failed (state 4).
    pub(super) active: Vec<Option<(String, bool)>>,
    pub attempts: Vec<Attempt>,
    pub scans: u32,
}

pub type Shared = Arc<Mutex<State>>;

/// The fake's Wi-Fi list: two PSK networks, one SAE-only (WPA3), one open, one enterprise (not offered).
pub fn seeded() -> Shared {
    let ap = |ssid: &str, strength, flags, wpa, rsn| Ap { ssid: ssid.into(), strength, flags, wpa, rsn };
    let aps = vec![
        ap("Casa 5G", 82, 1, 0, 0x100),
        ap("Escritorio", 64, 1, 0, 0x100),
        ap("Wifi6", 60, 1, 0, 0x400),
        ap("Cafe Livre", 45, 0, 0, 0),
        ap("Corp", 70, 1, 0, 0x200),
    ];
    Arc::new(Mutex::new(State {
        aps,
        profiles: vec![None; SLOTS],
        active: vec![None; SLOTS],
        attempts: Vec::new(),
        scans: 0,
    }))
}

/// Adds twelve more open and PSK networks (screenshots of a long list): "Vizinho 01" to "Vizinho 12".
pub fn add_many(state: &Shared) {
    let mut s = state.lock().unwrap();
    for i in 1..=12u32 {
        let flags = if i % 2 == 0 { 0 } else { 1 };
        let rsn = if i % 2 == 0 { 0 } else { 0x100 };
        s.aps.push(Ap { ssid: format!("Vizinho {i:02}"), strength: (90 - i * 4) as u8, flags, wpa: 0, rsn });
    }
}

/// Serves the fake on the session bus. The returned connection keeps it up while it lives. The name is claimed
/// again for a while if the previous fake has not released it yet (the bus drops it when its connection closes).
pub fn serve(state: Shared) -> Result<Connection, zbus::Error> {
    let mut last = None;
    for _ in 0..40 {
        match build(state.clone()) {
            Ok(conn) => return Ok(conn),
            Err(e) => {
                last = Some(e);
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
    Err(last.expect("at least one attempt"))
}

fn build(state: Shared) -> Result<Connection, zbus::Error> {
    let aps = state.lock().map(|s| s.aps.len()).unwrap_or(0);
    let mut builder = Builder::session()?
        .name(NM)?
        .serve_at(MANAGER, Manager(state.clone()))?
        .serve_at(DEVICE, Device)?
        .serve_at(DEVICE, Wireless(state.clone()))?
        .serve_at(SETTINGS, Settings_(state.clone()))?;
    for i in 0..aps {
        builder = builder.serve_at(format!("{AP_PREFIX}{}", i + 1), AccessPointIface { state: state.clone(), index: i })?;
    }
    for slot in 0..SLOTS {
        builder = builder
            .serve_at(format!("{PROFILE_PREFIX}{}", slot + 1), ip::SavedConn { state: state.clone(), slot })?
            .serve_at(format!("{ACTIVE_PREFIX}{}", slot + 1), ip::ActiveConn { state: state.clone(), slot })?
            .serve_at(format!("{}{}", ip::IP4_PREFIX, slot + 1), ip::Ip4 { state: state.clone(), slot })?;
    }
    builder.build()
}

pub(super) fn path_of(prefix: &str, slot: usize) -> OwnedObjectPath {
    OwnedObjectPath::try_from(format!("{prefix}{}", slot + 1)).expect("valid object path")
}

fn ap_path(index: usize) -> OwnedObjectPath {
    OwnedObjectPath::try_from(format!("{AP_PREFIX}{}", index + 1)).expect("valid object path")
}

fn string_of(v: &OwnedValue) -> Option<String> {
    String::try_from(v.try_clone().ok()?).ok()
}

/// The password in an `a{sa{sv}}` connection dictionary (the fake reads only what the owner sends).
pub(super) fn psk_of(dict: &HashMap<String, HashMap<String, OwnedValue>>) -> Option<String> {
    string_of(dict.get("802-11-wireless-security")?.get("psk")?)
}

fn ssid_of(dict: &HashMap<String, HashMap<String, OwnedValue>>) -> Option<String> {
    let bytes = Vec::<u8>::try_from(dict.get("802-11-wireless")?.get("ssid")?.try_clone().ok()?).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_open(state: &State, ssid: &str) -> bool {
    state.aps.iter().find(|a| a.ssid == ssid).is_some_and(|a| a.flags & 1 == 0)
}

/// Activates `ssid` with `psk`: the fake accepts the right password (or an open network) and fails the rest.
fn activate(state: &mut State, ssid: &str, psk: Option<&str>) -> Option<OwnedObjectPath> {
    let ok = psk.map_or(is_open(state, ssid), |p| p == FAKE_PSK);
    // NetworkManager has one active connection per network: activating again replaces the old one.
    for slot in state.active.iter_mut().filter(|a| a.as_ref().is_some_and(|(s, _)| s == ssid)) {
        *slot = None;
    }
    let slot = state.active.iter().position(Option::is_none)?;
    state.active[slot] = Some((ssid.to_string(), ok));
    Some(path_of(ACTIVE_PREFIX, slot))
}

struct Manager(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    #[zbus(property)]
    fn connectivity(&self) -> u32 {
        if self.0.lock().map(|s| s.active.iter().flatten().any(|(_, ok)| *ok)).unwrap_or(false) { 4 } else { 1 }
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        if self.0.lock().map(|s| s.active.iter().flatten().any(|(_, ok)| *ok)).unwrap_or(false) { 70 } else { 20 }
    }

    fn get_devices(&self) -> Vec<OwnedObjectPath> {
        vec![OwnedObjectPath::try_from(DEVICE).expect("valid path")]
    }

    #[zbus(property)]
    fn primary_connection(&self) -> OwnedObjectPath {
        let Ok(state) = self.0.lock() else { return root() };
        match state.active.iter().position(|a| matches!(a, Some((_, true)))) {
            Some(slot) => path_of(ACTIVE_PREFIX, slot),
            None => root(),
        }
    }

    fn add_and_activate_connection(
        &self,
        connection: HashMap<String, HashMap<String, OwnedValue>>,
        _device: OwnedObjectPath,
        _specific: OwnedObjectPath,
    ) -> zbus::fdo::Result<(OwnedObjectPath, OwnedObjectPath)> {
        let mut state = self.0.lock().map_err(|_| zbus::fdo::Error::Failed("lock".into()))?;
        let ssid = ssid_of(&connection).ok_or_else(|| zbus::fdo::Error::InvalidArgs("no ssid".into()))?;
        let psk = psk_of(&connection);
        let hidden = connection.get("802-11-wireless").and_then(|w| w.get("hidden")).is_some();
        let key_mgmt = connection
            .get("802-11-wireless-security")
            .and_then(|s| s.get("key-mgmt"))
            .and_then(string_of)
            .unwrap_or_default();
        state.attempts.push(Attempt { ssid: ssid.clone(), psk: psk.clone(), hidden, key_mgmt });
        // The stored settings keep the security section without its password: the password is a secret, kept apart.
        let mut dict = connection.clone();
        if let Some(security) = dict.get_mut("802-11-wireless-security") {
            security.remove("psk");
        }
        let slot = state.profiles.iter().position(Option::is_none).ok_or_else(|| zbus::fdo::Error::Failed("slots".into()))?;
        state.profiles[slot] = Some(Profile { ssid: ssid.clone(), dict, psk: psk.clone() });
        let active = activate(&mut state, &ssid, psk.as_deref()).ok_or_else(|| zbus::fdo::Error::Failed("slots".into()))?;
        Ok((path_of(PROFILE_PREFIX, slot), active))
    }

    fn activate_connection(
        &self,
        connection: OwnedObjectPath,
        _device: OwnedObjectPath,
        _specific: OwnedObjectPath,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let mut state = self.0.lock().map_err(|_| zbus::fdo::Error::Failed("lock".into()))?;
        let slot = (0..SLOTS)
            .find(|s| path_of(PROFILE_PREFIX, *s).as_str() == connection.as_str())
            .ok_or_else(|| zbus::fdo::Error::Failed("no such profile".into()))?;
        let profile = state.profiles[slot].clone().ok_or_else(|| zbus::fdo::Error::Failed("no profile".into()))?;
        activate(&mut state, &profile.ssid, profile.psk.as_deref())
            .ok_or_else(|| zbus::fdo::Error::Failed("slots".into()))
    }
}

struct Device;

#[zbus::interface(name = "org.freedesktop.NetworkManager.Device")]
impl Device {
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        2
    }

    #[zbus(property)]
    fn hw_address(&self) -> String {
        "02:00:00:00:00:01".into()
    }
}

struct Wireless(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl Wireless {
    fn get_access_points(&self) -> Vec<OwnedObjectPath> {
        let n = self.0.lock().map(|s| s.aps.len()).unwrap_or(0);
        (0..n).map(ap_path).collect()
    }

    fn request_scan(&self, _options: HashMap<String, OwnedValue>) {
        if let Ok(mut s) = self.0.lock() {
            s.scans += 1;
        }
    }

    /// Bit rate in kb/s.
    #[zbus(property)]
    fn bitrate(&self) -> u32 {
        866_000
    }

    #[zbus(property)]
    fn active_access_point(&self) -> OwnedObjectPath {
        let Ok(state) = self.0.lock() else { return root() };
        let active = state.active.iter().flatten().find(|(_, ok)| *ok).map(|(ssid, _)| ssid.clone());
        match active.and_then(|ssid| state.aps.iter().position(|a| a.ssid == ssid)) {
            Some(i) => ap_path(i),
            None => root(),
        }
    }
}

fn root() -> OwnedObjectPath {
    OwnedObjectPath::try_from("/").expect("valid path")
}

struct AccessPointIface {
    state: Shared,
    index: usize,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
impl AccessPointIface {
    #[zbus(property)]
    fn ssid(&self) -> Vec<u8> {
        self.ap().map(|a| a.ssid.into_bytes()).unwrap_or_default()
    }
    #[zbus(property)]
    fn strength(&self) -> u8 {
        self.ap().map_or(0, |a| a.strength)
    }
    #[zbus(property)]
    fn flags(&self) -> u32 {
        self.ap().map_or(0, |a| a.flags)
    }
    #[zbus(property)]
    fn wpa_flags(&self) -> u32 {
        self.ap().map_or(0, |a| a.wpa)
    }
    #[zbus(property)]
    fn rsn_flags(&self) -> u32 {
        self.ap().map_or(0, |a| a.rsn)
    }

    /// MHz: the networks named "5G" are on 5 GHz, the others on 2.4 GHz.
    #[zbus(property)]
    fn frequency(&self) -> u32 {
        if self.ap().is_some_and(|a| a.ssid.contains("5G")) { 5180 } else { 2437 }
    }
}

impl AccessPointIface {
    fn ap(&self) -> Option<Ap> {
        self.state.lock().ok()?.aps.get(self.index).cloned()
    }
}

struct Settings_(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings")]
impl Settings_ {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        let Ok(state) = self.0.lock() else { return Vec::new() };
        (0..SLOTS).filter(|s| state.profiles[*s].is_some()).map(|s| path_of(PROFILE_PREFIX, s)).collect()
    }
}

/// The tests share the bus name of NetworkManager, so each one holds this lock while its fake is up.
pub static SERIAL: Mutex<()> = Mutex::new(());

/// The seed for the screenshots: connected to "Casa 5G" with a saved profile.
pub fn online(state: &Shared) {
    let mut s = state.lock().unwrap();
    s.active[0] = Some(("Casa 5G".into(), true));
    s.profiles[0] = Some(Profile { ssid: "Casa 5G".into(), dict: ip::profile_dict("Casa 5G"), psk: Some(FAKE_PSK.into()) });
}

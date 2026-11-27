//! The zbus proxies of BlueZ (`org.bluez`) the owner calls (blocking). Only `bluez.rs` uses them.

use std::collections::HashMap;
pub(super) use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

/// `GetManagedObjects`: every object under `/` with its interfaces and their properties.
pub(super) type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

#[zbus::proxy(interface = "org.freedesktop.DBus.ObjectManager", default_service = "org.bluez", default_path = "/")]
pub(super) trait ObjectManager {
    fn get_managed_objects(&self) -> zbus::Result<Objects>;
}

#[zbus::proxy(interface = "org.bluez.Adapter1", default_service = "org.bluez")]
pub(super) trait Adapter {
    fn start_discovery(&self) -> zbus::Result<()>;
    fn stop_discovery(&self) -> zbus::Result<()>;
    fn remove_device(&self, device: ObjectPath<'_>) -> zbus::Result<()>;
    #[zbus(property)]
    fn powered(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn set_powered(&self, value: bool) -> zbus::Result<()>;
}

/// systemd's manager, for the restart of `bluetooth.service` (`RestartUnit`).
#[zbus::proxy(interface = "org.freedesktop.systemd1.Manager", default_service = "org.freedesktop.systemd1", default_path = "/org/freedesktop/systemd1")]
pub(super) trait SystemdManager {
    fn restart_unit(&self, name: &str, mode: &str) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(interface = "org.bluez.Device1", default_service = "org.bluez")]
pub(super) trait Device {
    fn connect(&self) -> zbus::Result<()>;
    fn disconnect(&self) -> zbus::Result<()>;
    fn pair(&self) -> zbus::Result<()>;
    fn cancel_pairing(&self) -> zbus::Result<()>;
    #[zbus(property)]
    fn set_trusted(&self, value: bool) -> zbus::Result<()>;
}

#[zbus::proxy(interface = "org.bluez.AgentManager1", default_service = "org.bluez", default_path = "/org/bluez")]
pub(super) trait AgentManager {
    fn register_agent(&self, agent: ObjectPath<'_>, capability: &str) -> zbus::Result<()>;
    fn request_default_agent(&self, agent: ObjectPath<'_>) -> zbus::Result<()>;
}

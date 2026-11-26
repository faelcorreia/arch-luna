//! The fake's device objects: `Device1` (pair with the agent, connect, trust) and `Battery1`. Part of `fake.rs`.

use super::*;

pub(super) struct DeviceIface {
    pub(super) state: Shared,
    pub(super) address: String,
}

impl DeviceIface {
    fn with<T>(&self, f: impl FnOnce(&mut FakeDev) -> T) -> zbus::fdo::Result<T> {
        let mut s = self.state.lock().map_err(|_| zbus::fdo::Error::Failed("poisoned".into()))?;
        let d = find_mut(&mut s, &self.address).ok_or(zbus::fdo::Error::Failed("org.bluez.Error.DoesNotExist".into()))?;
        Ok(f(d))
    }

    /// The pairing as BlueZ runs it: the agent is asked (confirmation or passkey), and a refusal fails the pairing.
    fn pair_with_agent(&self) -> zbus::fdo::Result<()> {
        let (mode, agent, conn) = {
            let mut s = self.state.lock().map_err(|_| zbus::fdo::Error::Failed("poisoned".into()))?;
            s.log.push(format!("pair {}", self.address));
            let mode = find_mut(&mut s, &self.address).map(|d| d.pair);
            (mode, s.agent.clone(), s.conn.clone())
        };
        let mode = mode.ok_or(zbus::fdo::Error::Failed("org.bluez.Error.DoesNotExist".into()))?;
        if mode == PairMode::NotInRange {
            return Err(zbus::fdo::Error::Failed("org.bluez.Error.AuthenticationCanceled".into()));
        }
        let (sender, agent_path) = agent.ok_or(zbus::fdo::Error::Failed("org.bluez.Error.AgentNotRegistered".into()))?;
        let conn = conn.ok_or(zbus::fdo::Error::Failed("no connection".into()))?;
        let device = OwnedObjectPath::try_from(device_path(&self.address)).expect("valid path");
        let dest = Some(sender.as_str());
        let iface = Some("org.bluez.Agent1");
        match mode {
            // BlueZ asks for a PIN or a passkey: the agent's reply is the code, which the fake records.
            PairMode::TypePin => {
                let reply = conn
                    .call_method(dest, agent_path.as_str(), iface, "RequestPinCode", &(device,))
                    .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                let pin: String = reply.body().deserialize().map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                self.state.lock().map(|mut s| s.log.push(format!("pin {pin}"))).ok();
            }
            PairMode::TypePasskey => {
                let reply = conn
                    .call_method(dest, agent_path.as_str(), iface, "RequestPasskey", &(device,))
                    .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                let passkey: u32 = reply.body().deserialize().map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                self.state.lock().map(|mut s| s.log.push(format!("passkey {passkey:06}"))).ok();
            }
            PairMode::Passkey => {
                self.state.lock().map(|mut s| s.log.push(format!("agent DisplayPasskey {}", self.address))).ok();
                conn.call_method(dest, agent_path.as_str(), iface, "DisplayPasskey", &(device, PASSKEY, 0u16))
                    .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
            }
            _ => {
                self.state.lock().map(|mut s| s.log.push(format!("agent RequestConfirmation {}", self.address))).ok();
                conn.call_method(dest, agent_path.as_str(), iface, "RequestConfirmation", &(device, CONFIRM_CODE))
                    .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
            }
        }
        self.with(|d| d.paired = true)
    }
}

#[zbus::interface(name = "org.bluez.Device1")]
impl DeviceIface {
    fn pair(&self) -> zbus::fdo::Result<()> {
        self.pair_with_agent()
    }

    fn connect(&self) -> zbus::fdo::Result<()> {
        let paired = self.with(|d| d.paired)?;
        if !paired {
            return Err(zbus::fdo::Error::Failed("org.bluez.Error.NotAvailable".into()));
        }
        self.with(|d| d.connected = true)?;
        self.state.lock().map(|mut s| s.log.push(format!("connect {}", self.address))).ok();
        Ok(())
    }

    fn disconnect(&self) -> zbus::fdo::Result<()> {
        self.with(|d| d.connected = false)?;
        self.state.lock().map(|mut s| s.log.push(format!("disconnect {}", self.address))).ok();
        Ok(())
    }

    fn cancel_pairing(&self) -> zbus::fdo::Result<()> {
        self.state.lock().map(|mut s| s.log.push(format!("cancel {}", self.address))).ok();
        Ok(())
    }

    #[zbus(property)]
    fn paired(&self) -> bool {
        self.with(|d| d.paired).unwrap_or(false)
    }

    #[zbus(property)]
    fn connected(&self) -> bool {
        self.with(|d| d.connected).unwrap_or(false)
    }

    #[zbus(property)]
    fn trusted(&self) -> bool {
        self.with(|d| d.trusted).unwrap_or(false)
    }

    #[zbus(property)]
    fn set_trusted(&self, value: bool) {
        let _ = self.with(|d| d.trusted = value);
    }
}

pub(super) struct BatteryIface {
    pub(super) state: Shared,
    pub(super) address: String,
}

#[zbus::interface(name = "org.bluez.Battery1")]
impl BatteryIface {
    #[zbus(property)]
    fn percentage(&self) -> u8 {
        self.state
            .lock()
            .ok()
            .and_then(|s| s.devices.iter().find(|d| d.address == self.address).and_then(|d| d.battery))
            .unwrap_or(0)
    }
}

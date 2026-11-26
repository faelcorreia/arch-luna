//! The pairing agent (`org.bluez.Agent1`, capability `KeyboardDisplay`), served on the owner's main connection.
//! BlueZ calls it while a pairing runs. A code the device shows is displayed (`PromptKind::Show`: B cancels). A
//! confirmation is shown (`Confirm`: A yes, B no), or accepted alone for the device of an automatic pairing. A legacy
//! pairing asks for a PIN or a passkey typed on the device: Luna makes a random 6-digit code, shows it (`Type`: A when
//! it is typed, B rejects), and gives the same code to BlueZ on A. A gamepad cannot type: its PIN is `0000` and its
//! passkey 0, with no prompt. Every answer waits for `Answers` (from `Request::BtReply`) for the pairing time; no answer is a
//! rejection.

use super::classify::address_of_path;
use crate::core::{Event, PromptKind};
use std::fs::File;
use std::io::Read;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use zbus::blocking::Connection;
use zbus::zvariant::ObjectPath;

/// Where the agent is served on the main connection.
pub const AGENT_PATH: &str = "/org/luna/bluetooth/agent";

/// The answer to a confirmation the agent waits for. Only one can wait at a time. `auto` is the device an automatic
/// pairing (item 14) runs for: its Just Works or confirmation is accepted without a prompt. A typed code is never
/// accepted that way; it still goes to the screen.
pub struct Answers {
    waiting: Mutex<Option<Sender<bool>>>,
    auto: Mutex<Option<String>>,
    /// The gamepads of the last read (their addresses): a gamepad cannot type a code, so its PIN is `0000` and its
    /// passkey 0, answered without a prompt (`request_pin_code`, `request_passkey`).
    gamepads: Mutex<Vec<String>>,
}

impl Default for Answers {
    fn default() -> Self {
        Answers::new()
    }
}

impl Answers {
    pub fn new() -> Answers {
        Answers { waiting: Mutex::new(None), auto: Mutex::new(None), gamepads: Mutex::new(Vec::new()) }
    }

    /// The gamepads of the read just made (the owner sets them on each read).
    pub fn set_gamepads(&self, addresses: Vec<String>) {
        *self.gamepads.lock().unwrap_or_else(|e| e.into_inner()) = addresses;
    }

    pub fn is_gamepad(&self, address: &str) -> bool {
        self.gamepads.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|a| a == address)
    }

    /// The device of the automatic pairing in progress (`None` when there is none).
    pub fn set_auto(&self, address: Option<String>) {
        *self.auto.lock().unwrap_or_else(|e| e.into_inner()) = address;
    }

    /// True when the automatic pairing in progress is for this device.
    pub fn auto_accepts(&self, address: &str) -> bool {
        self.auto.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(address)
    }

    /// Answers the confirmation in progress. False when none waits.
    pub fn answer(&self, accept: bool) -> bool {
        let tx = self.waiting.lock().unwrap_or_else(|e| e.into_inner()).take();
        tx.is_some_and(|tx| tx.send(accept).is_ok())
    }

    /// Starts waiting before the prompt is shown, so an answer that comes at once is not lost.
    fn arm(&self) -> Receiver<bool> {
        let (tx, rx) = channel();
        *self.waiting.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        rx
    }

    fn disarm(&self) {
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

/// What the agent needs: where to send the prompts, the answers, and how long a confirmation may wait.
pub struct Link {
    pub events: Sender<Event>,
    pub answers: Arc<Answers>,
    pub wait: Duration,
}

pub struct Agent(Link);

/// Serves the agent on `conn` (the main connection; BlueZ calls the agent on the connection that registered it).
pub fn export(conn: &Connection, link: Link) -> Result<(), String> {
    conn.object_server().at(AGENT_PATH, Agent(link)).map(|_| ()).map_err(|e| e.to_string())
}

/// A random number below 1,000,000 from `/dev/urandom`: the code of a legacy pairing.
pub fn random_code() -> Result<u32, String> {
    let mut b = [0u8; 4];
    File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| e.to_string())?;
    Ok(u32::from_le_bytes(b) % 1_000_000)
}

impl Agent {
    /// Sends a prompt for a device, from its path. A path that is not a device is refused.
    fn prompt(&self, device: &ObjectPath<'_>, code: String, kind: PromptKind) -> Result<(), String> {
        let address = address_of_path(device.as_str()).ok_or("not a device path")?;
        let _ = self.0.events.send(Event::BtPrompt { address, code, kind });
        Ok(())
    }

    /// Shows the code and waits for the user's answer: true (A) gives the pairing its go-ahead, anything else
    /// (B, or no answer in time) is a rejection.
    fn await_answer(&self, device: &ObjectPath<'_>, code: String, kind: PromptKind) -> zbus::fdo::Result<()> {
        let rx = self.0.answers.arm();
        if let Err(e) = self.prompt(device, code, kind) {
            self.0.answers.disarm();
            return Err(zbus::fdo::Error::Failed(e));
        }
        let accepted = rx.recv_timeout(self.0.wait).unwrap_or(false);
        self.0.answers.disarm();
        if accepted {
            Ok(())
        } else {
            Err(zbus::fdo::Error::Failed("pairing rejected".into()))
        }
    }

    /// True when the device is the one of an automatic pairing (its confirmation needs no answer from the user).
    fn auto_pairing(&self, device: &ObjectPath<'_>) -> bool {
        address_of_path(device.as_str()).is_some_and(|a| self.0.answers.auto_accepts(&a))
    }

    /// True when the device is a gamepad (from the last read): it cannot type, so the agent answers for it.
    fn gamepad(&self, device: &ObjectPath<'_>) -> bool {
        address_of_path(device.as_str()).is_some_and(|a| self.0.answers.is_gamepad(&a))
    }

    /// A code Luna makes for the device to take (legacy PIN or passkey): shown, and returned to BlueZ on A.
    fn typed_code(&self, device: &ObjectPath<'_>) -> zbus::fdo::Result<u32> {
        let code = random_code().map_err(zbus::fdo::Error::Failed)?;
        self.await_answer(device, format!("{code:06}"), PromptKind::Type)?;
        Ok(code)
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}

    fn display_pin_code(&self, device: ObjectPath<'_>, pin: &str) -> zbus::fdo::Result<()> {
        self.prompt(&device, pin.to_string(), PromptKind::Show).map_err(zbus::fdo::Error::Failed)
    }

    fn display_passkey(&self, device: ObjectPath<'_>, passkey: u32, _entered: u16) -> zbus::fdo::Result<()> {
        self.prompt(&device, format!("{passkey:06}"), PromptKind::Show).map_err(zbus::fdo::Error::Failed)
    }

    /// A PIN for a legacy device: a gamepad gets `0000` at once; any other device gets Luna's code, typed on the
    /// device by the user.
    fn request_pin_code(&self, device: ObjectPath<'_>) -> zbus::fdo::Result<String> {
        if self.gamepad(&device) {
            return Ok("0000".into());
        }
        Ok(format!("{:06}", self.typed_code(&device)?))
    }

    /// A passkey for a device: a gamepad gets 0 at once; any other device gets Luna's code, typed on the device.
    fn request_passkey(&self, device: ObjectPath<'_>) -> zbus::fdo::Result<u32> {
        if self.gamepad(&device) {
            return Ok(0);
        }
        self.typed_code(&device)
    }

    fn request_confirmation(&self, device: ObjectPath<'_>, passkey: u32) -> zbus::fdo::Result<()> {
        if self.auto_pairing(&device) {
            return Ok(());
        }
        self.await_answer(&device, format!("{passkey:06}"), PromptKind::Confirm)
    }

    fn request_authorization(&self, device: ObjectPath<'_>) -> zbus::fdo::Result<()> {
        if self.auto_pairing(&device) {
            return Ok(());
        }
        self.await_answer(&device, String::new(), PromptKind::Confirm)
    }

    /// Service authorization (after the pairing, for the profiles of a trusted device): the user paired it.
    fn authorize_service(&self, _device: ObjectPath<'_>, _uuid: &str) -> zbus::fdo::Result<()> {
        Ok(())
    }

    fn cancel(&self) {
        self.0.answers.answer(false);
    }
}

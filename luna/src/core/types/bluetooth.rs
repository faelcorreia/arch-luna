//! Bluetooth data the owner sends (`adapters/bluetooth.rs`) and the core keeps: the adapter, the devices in range
//! and paired, their type and state. Re-exported by `core/types.rs`.

/// What a device is for, from its BlueZ icon, class or appearance (`adapters/bluetooth/classify.rs`). The list
/// groups by it, in this order: controllers, audio, keyboard and mouse, the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Controller,
    Audio,
    Input,
    Other,
}

impl DeviceKind {
    /// The groups of the list, in order (the header rows).
    pub const GROUPS: [DeviceKind; 4] = [DeviceKind::Controller, DeviceKind::Audio, DeviceKind::Input, DeviceKind::Other];

    /// Icon and group index the .slint files read (0 controller, 1 audio, 2 keyboard and mouse, 3 other).
    pub fn code(self) -> i32 {
        match self {
            DeviceKind::Controller => 0,
            DeviceKind::Audio => 1,
            DeviceKind::Input => 2,
            DeviceKind::Other => 3,
        }
    }
}

/// A Bluetooth device the adapter knows: in range (during a search) or already known to BlueZ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtDevice {
    /// `AA:BB:CC:DD:EE:FF`.
    pub address: String,
    /// The name BlueZ has; empty for a device that sent no name (shown by its address).
    pub name: String,
    pub kind: DeviceKind,
    pub paired: bool,
    pub trusted: bool,
    pub connected: bool,
    /// Battery level, 0 to 100, when the device reports it.
    pub battery: Option<u8>,
    /// Signal (dBm), only while a search sees the device.
    pub rssi: Option<i16>,
}

/// The Bluetooth state as the owner read it: a fresh read, not a diff.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BtSnapshot {
    /// There is a Bluetooth adapter (BlueZ has an `Adapter1`). False is the quiet "No Bluetooth adapter" state.
    pub adapter: bool,
    pub powered: bool,
    /// A search is running (`Discovering`).
    pub discovering: bool,
    pub devices: Vec<BtDevice>,
}

/// What the passkey screen asks the user to do with a code. `Show`: the code is typed on the device, B cancels.
/// `Confirm`: A confirms the code on the device, B rejects. `Type`: the code (made by Luna for a legacy keyboard or
/// controller) is typed on the device; A says it is done and the code goes back to BlueZ, B rejects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    Show,
    Confirm,
    Type,
}

impl PromptKind {
    /// 0 show, 1 confirm, 2 type (the .slint files read it).
    pub fn code(self) -> i32 {
        match self {
            PromptKind::Show => 0,
            PromptKind::Confirm => 1,
            PromptKind::Type => 2,
        }
    }
}

/// An operation on one device, as the owner reports its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtOp {
    Pair,
    Connect,
    Disconnect,
    Forget,
}

impl BtOp {
    /// 1 to 4 (0 means none), as the .slint files read it (`busy` and `failed` on the device screen).
    pub fn code(self) -> i32 {
        match self {
            BtOp::Pair => 1,
            BtOp::Connect => 2,
            BtOp::Disconnect => 3,
            BtOp::Forget => 4,
        }
    }
}

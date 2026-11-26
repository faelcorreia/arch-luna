//! Pure rules of the Bluetooth owner (no D-Bus): what kind of device it is (from BlueZ's icon, class or appearance),
//! and the object paths of BlueZ to and from the address (`AA:BB:CC:DD:EE:FF` is `dev_AA_BB_CC_DD_EE_FF`).

use crate::core::DeviceKind;

/// Appearance values of a gamepad (0x03C4) and a joystick (0x03C3) (the HID appearance group, 0x03C0).
const APPEARANCE_GAMEPAD: u16 = 0x03C4;
const APPEARANCE_JOYSTICK: u16 = 0x03C3;
/// Major device class (bits 8 to 12 of the class of device): 0x04 audio and video, 0x05 peripheral.
const MAJOR_AUDIO: u32 = 0x04;
const MAJOR_PERIPHERAL: u32 = 0x05;

/// The kind of a device. A gamepad (icon `input-gaming` or its appearance) is a controller; audio is an audio
/// device; a keyboard, mouse or tablet is an input device; the rest is other.
pub fn classify(icon: &str, class: Option<u32>, appearance: Option<u16>) -> DeviceKind {
    let major = class.map(|c| (c >> 8) & 0x1f);
    if icon.starts_with("input-gaming") || appearance.is_some_and(|a| a == APPEARANCE_GAMEPAD || a == APPEARANCE_JOYSTICK) {
        DeviceKind::Controller
    } else if icon.starts_with("audio-") || major == Some(MAJOR_AUDIO) {
        DeviceKind::Audio
    } else if icon.starts_with("input-") || major == Some(MAJOR_PERIPHERAL) {
        DeviceKind::Input
    } else {
        DeviceKind::Other
    }
}

/// `AA:BB:CC:DD:EE:FF` from a device path (`/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF`). None for another path.
pub fn address_of_path(path: &str) -> Option<String> {
    let last = path.rsplit('/').next()?;
    let hex = last.strip_prefix("dev_")?;
    let parts: Vec<&str> = hex.split('_').collect();
    if parts.len() != 6 || parts.iter().any(|p| p.len() != 2 || !p.chars().all(|c| c.is_ascii_hexdigit())) {
        return None;
    }
    Some(parts.join(":").to_uppercase())
}

/// The device path under an adapter path for an address (`AA:BB:CC:DD:EE:FF`).
pub fn path_of_address(adapter: &str, address: &str) -> String {
    format!("{adapter}/dev_{}", address.replace(':', "_"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controllers_are_gamepads_by_icon_or_appearance() {
        assert_eq!(classify("input-gaming", Some(0x002508), None), DeviceKind::Controller, "DualSense, Xbox");
        assert_eq!(classify("", None, Some(0x03C4)), DeviceKind::Controller, "gamepad appearance");
        assert_eq!(classify("", None, Some(0x03C3)), DeviceKind::Controller, "joystick appearance");
    }

    #[test]
    fn headsets_and_speakers_are_audio() {
        assert_eq!(classify("audio-headset", Some(0x240404), None), DeviceKind::Audio);
        assert_eq!(classify("audio-card", None, None), DeviceKind::Audio);
        assert_eq!(classify("", Some(0x240414), None), DeviceKind::Audio, "audio class with no icon");
    }

    #[test]
    fn keyboards_and_mice_are_input() {
        assert_eq!(classify("input-keyboard", Some(0x002540), None), DeviceKind::Input);
        assert_eq!(classify("input-mouse", Some(0x002580), None), DeviceKind::Input);
        assert_eq!(classify("", Some(0x000580), None), DeviceKind::Input, "peripheral class");
    }

    #[test]
    fn everything_else_is_other() {
        assert_eq!(classify("phone", Some(0x00020c), None), DeviceKind::Other);
        assert_eq!(classify("", None, None), DeviceKind::Other);
    }

    #[test]
    fn device_paths_and_addresses_convert_both_ways() {
        let path = path_of_address("/org/bluez/hci0", "aa:bb:cc:01:02:03");
        assert_eq!(path, "/org/bluez/hci0/dev_aa_bb_cc_01_02_03");
        assert_eq!(address_of_path(&path).as_deref(), Some("AA:BB:CC:01:02:03"));
        assert_eq!(address_of_path("/org/bluez/hci0"), None);
        assert_eq!(address_of_path("/org/bluez/hci0/dev_XYZ"), None);
    }
}

//! Pure rules of the Bluetooth owner (no D-Bus): what kind of device it is (from BlueZ's icon, class, appearance,
//! service UUIDs and name), and the object paths of BlueZ to and from the address (`AA:BB:CC:DD:EE:FF` is
//! `dev_AA_BB_CC_DD_EE_FF`). The auto-pairing of controllers (item 14) asks for `Controller` only.

use crate::core::DeviceKind;

/// Appearance values of a gamepad (0x03C4) and a joystick (0x03C3) (the HID appearance group, 0x03C0).
const APPEARANCE_GAMEPAD: u16 = 0x03C4;
const APPEARANCE_JOYSTICK: u16 = 0x03C3;
/// Major device class (bits 8 to 12 of the class of device): 0x04 audio and video, 0x05 peripheral.
const MAJOR_AUDIO: u32 = 0x04;
const MAJOR_PERIPHERAL: u32 = 0x05;
/// Minor classes of a peripheral with no keyboard or pointing type bits, in the low byte of the class: 0x0504 is a
/// gamepad and 0x0508 a joystick (the bits 2 to 7 of the class, so the device's limited-discoverable bit is ignored).
const MINOR_GAMEPAD: u32 = 0x04;
const MINOR_JOYSTICK: u32 = 0x08;
/// The HID (0x1124) and HOG (0x1812) service UUIDs, as BlueZ lists them.
const HID_UUIDS: [&str; 2] = ["00001124-0000-1000-8000-00805f9b34fb", "00001812-0000-1000-8000-00805f9b34fb"];
/// Names that make a HID device a gamepad (lower case, matched inside the name).
const GAMEPAD_NAMES: [&str; 8] = ["xbox", "dualsense", "dualshock", "wireless controller", "8bitdo", "gamepad", "joy-con", "pro controller"];

/// The kind of a device. A gamepad is a controller: its icon `input-gaming`, its appearance, a gamepad or joystick
/// class, or a HID service with a gamepad's name. Audio is an audio device; a keyboard, mouse or tablet is an input
/// device; the rest is other.
pub fn classify(icon: &str, class: Option<u32>, appearance: Option<u16>, uuids: &[String], name: &str) -> DeviceKind {
    let major = class.map(|c| (c >> 8) & 0x1f);
    if icon.starts_with("input-gaming")
        || appearance.is_some_and(|a| a == APPEARANCE_GAMEPAD || a == APPEARANCE_JOYSTICK)
        || is_gamepad_class(class)
        || is_hid_gamepad(uuids, name)
    {
        DeviceKind::Controller
    } else if icon.starts_with("audio-") || major == Some(MAJOR_AUDIO) {
        DeviceKind::Audio
    } else if icon.starts_with("input-") || major == Some(MAJOR_PERIPHERAL) {
        DeviceKind::Input
    } else {
        DeviceKind::Other
    }
}

/// A peripheral of the gamepad or joystick minor class (the type bits of a keyboard or a pointer exclude it).
fn is_gamepad_class(class: Option<u32>) -> bool {
    class.is_some_and(|c| (c >> 8) & 0x1f == MAJOR_PERIPHERAL && matches!(c & 0xFC, MINOR_GAMEPAD | MINOR_JOYSTICK))
}

/// A HID or HOG service and a name a gamepad has (a keyboard with HID is not one, its name is not a gamepad's).
fn is_hid_gamepad(uuids: &[String], name: &str) -> bool {
    let hid = uuids.iter().any(|u| HID_UUIDS.iter().any(|h| u.eq_ignore_ascii_case(h)));
    let name = name.to_lowercase();
    hid && GAMEPAD_NAMES.iter().any(|g| name.contains(g))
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

    const HID: &str = "00001812-0000-1000-8000-00805F9B34FB";

    fn hid() -> Vec<String> {
        vec![HID.to_string()]
    }

    #[test]
    fn controllers_are_gamepads_by_icon_or_appearance() {
        assert_eq!(classify("input-gaming", Some(0x002508), None, &[], ""), DeviceKind::Controller, "DualSense, Xbox");
        assert_eq!(classify("", None, Some(0x03C4), &[], ""), DeviceKind::Controller, "gamepad appearance");
        assert_eq!(classify("", None, Some(0x03C3), &[], ""), DeviceKind::Controller, "joystick appearance");
    }

    #[test]
    fn gamepad_and_joystick_classes_are_controllers() {
        assert_eq!(classify("", Some(0x000508), None, &[], ""), DeviceKind::Controller, "joystick class");
        assert_eq!(classify("", Some(0x000504), None, &[], ""), DeviceKind::Controller, "gamepad class");
        assert_eq!(classify("", Some(0x002508), None, &[], ""), DeviceKind::Controller, "class with the discoverable bit");
    }

    #[test]
    fn fixtures_dualsense_xbox_and_8bitdo_are_controllers() {
        // DualSense: BlueZ's icon and class.
        assert_eq!(classify("input-gaming", Some(0x002508), None, &[], "DualSense Wireless Controller"), DeviceKind::Controller);
        // Xbox wireless: no icon, no class from the pad; the HID service and its name.
        assert_eq!(classify("", None, None, &hid(), "Xbox Wireless Controller"), DeviceKind::Controller);
        // 8BitDo Ultimate: its class, with and without the HID service.
        assert_eq!(classify("", Some(0x002508), None, &hid(), "8BitDo Ultimate Wireless"), DeviceKind::Controller);
        assert_eq!(classify("", Some(0x002508), None, &[], "8BitDo Ultimate Wireless"), DeviceKind::Controller);
    }

    #[test]
    fn hid_without_a_gamepad_name_or_without_hid_is_not_a_controller() {
        assert_eq!(classify("", None, None, &[], "Xbox Wireless Controller"), DeviceKind::Other, "name without HID");
        assert_eq!(classify("", None, None, &hid(), "Teclado K"), DeviceKind::Other, "HID with another name");
    }

    #[test]
    fn fixtures_headset_and_keyboard_are_not_controllers() {
        assert_eq!(classify("audio-headset", Some(0x240404), None, &hid(), "Fone Sony"), DeviceKind::Audio, "headset");
        assert_eq!(classify("input-keyboard", Some(0x002540), None, &hid(), "Teclado K"), DeviceKind::Input, "keyboard");
    }

    #[test]
    fn headsets_and_speakers_are_audio() {
        assert_eq!(classify("audio-headset", Some(0x240404), None, &[], ""), DeviceKind::Audio);
        assert_eq!(classify("audio-card", None, None, &[], ""), DeviceKind::Audio);
        assert_eq!(classify("", Some(0x240414), None, &[], ""), DeviceKind::Audio, "audio class with no icon");
    }

    #[test]
    fn keyboards_and_mice_are_input() {
        assert_eq!(classify("input-keyboard", Some(0x002540), None, &[], ""), DeviceKind::Input);
        assert_eq!(classify("input-mouse", Some(0x002580), None, &[], ""), DeviceKind::Input);
        assert_eq!(classify("", Some(0x000580), None, &[], ""), DeviceKind::Input, "peripheral class");
    }

    #[test]
    fn everything_else_is_other() {
        assert_eq!(classify("phone", Some(0x00020c), None, &[], ""), DeviceKind::Other);
        assert_eq!(classify("", None, None, &[], ""), DeviceKind::Other);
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

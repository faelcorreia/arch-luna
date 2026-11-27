//! The locator over fake trees: a `cmdline` file, a `dev` tree (by-uuid, by-label, mapper) and a `sysfs` tree
//! (class/block, the partitions' parent folders, dm slaves). The links are the real ones (relative symlinks that
//! resolve), so the same code path runs as on the device.

use super::{locate, Kind, Location, Roots};
use crate::core::VaultWhy;
use std::fs;
use std::path::{Path, PathBuf};

struct Fake {
    root: PathBuf,
}

impl Fake {
    fn new(name: &str) -> Fake {
        let root = std::env::temp_dir().join(format!("luna-locate-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("dev/disk/by-uuid")).unwrap();
        fs::create_dir_all(root.join("dev/disk/by-label")).unwrap();
        fs::create_dir_all(root.join("dev/mapper")).unwrap();
        fs::create_dir_all(root.join("sys/class/block")).unwrap();
        fs::create_dir_all(root.join("sys/devices")).unwrap();
        fs::create_dir_all(root.join("sys/block")).unwrap();
        fs::write(root.join("cmdline"), "").unwrap();
        Fake { root }
    }

    fn roots(&self) -> Roots {
        Roots { cmdline: self.root.join("cmdline"), dev: self.root.join("dev"), sysfs: self.root.join("sys") }
    }

    fn cmdline(&self, text: &str) {
        fs::write(self.root.join("cmdline"), text).unwrap();
    }

    /// A disk and its partitions: `(name, label)` pairs. Each partition is a device node, a sysfs folder under the
    /// disk's, and a by-label link when it has a label.
    fn disk(&self, disk: &str, parts: &[(&str, Option<&str>)]) {
        let folder = self.root.join("sys/devices/fake").join(disk);
        fs::create_dir_all(&folder).unwrap();
        std::os::unix::fs::symlink(Path::new("../../devices/fake").join(disk), self.root.join("sys/class/block").join(disk)).unwrap();
        for (name, label) in parts {
            let part = folder.join(name);
            fs::create_dir_all(&part).unwrap();
            fs::write(part.join("partition"), "1\n").unwrap();
            std::os::unix::fs::symlink(Path::new("../../devices/fake").join(disk).join(name), self.root.join("sys/class/block").join(name)).unwrap();
            fs::write(self.root.join("dev").join(name), "").unwrap();
            if let Some(label) = label {
                std::os::unix::fs::symlink(Path::new("../../").join(name), self.root.join("dev/disk/by-label").join(label)).unwrap();
            }
        }
    }

    fn uuid(&self, uuid: &str, part: &str) {
        std::os::unix::fs::symlink(Path::new("../../").join(part), self.root.join("dev/disk/by-uuid").join(uuid)).unwrap();
    }

    /// Ventoy's device-mapper node over one partition of a disk: `/dev/mapper/ventoy` → `dm-0`, slave `part`.
    fn ventoy_mapper(&self, part: &str) {
        fs::write(self.root.join("dev/dm-0"), "").unwrap();
        std::os::unix::fs::symlink("../dm-0", self.root.join("dev/mapper/ventoy")).unwrap();
        fs::create_dir_all(self.root.join("sys/block/dm-0/slaves").join(part)).unwrap();
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn found(f: &Fake, part: &str, kind: Kind) -> Location {
    Location::Found { partition: f.root.join("dev").join(part), kind }
}

#[test]
fn ventoy_is_found_by_the_uuid_on_the_command_line() {
    let f = Fake::new("ventoy-uuid");
    f.disk("sdb", &[("sdb1", Some("Ventoy")), ("sdb2", None)]);
    f.uuid("1A2B-3C4D", "sdb1");
    f.cmdline("BOOT_IMAGE=x archisosearchuuid=1A2B-3C4D quiet");
    assert_eq!(locate(&f.roots()), found(&f, "sdb1", Kind::Ventoy));
}

#[test]
fn ventoy_is_found_through_the_dm_node_when_there_is_no_uuid() {
    let f = Fake::new("ventoy-mapper");
    f.disk("sdb", &[("sdb1", Some("Ventoy"))]);
    f.ventoy_mapper("sdb1");
    f.cmdline("BOOT_IMAGE=x quiet");
    assert_eq!(locate(&f.roots()), found(&f, "sdb1", Kind::Ventoy));
}

#[test]
fn a_luna_data_partition_on_the_boot_stick_is_found() {
    let f = Fake::new("luna-data");
    f.disk("sdb", &[("sdb1", Some("ARCHISO")), ("sdb2", Some("LUNADATA"))]);
    f.uuid("2026-11-26-10-00-00-00", "sdb1");
    f.cmdline("archisosearchuuid=2026-11-26-10-00-00-00");
    assert_eq!(locate(&f.roots()), found(&f, "sdb2", Kind::LunaData));
}

#[test]
fn a_second_stick_with_a_luna_data_partition_is_ignored() {
    let f = Fake::new("second-stick");
    f.disk("sdb", &[("sdb1", Some("ARCHISO"))]);
    f.disk("sdc", &[("sdc1", Some("LUNADATA"))]);
    f.uuid("1A2B-3C4D", "sdb1");
    f.cmdline("archisosearchuuid=1A2B-3C4D");
    assert_eq!(locate(&f.roots()), Location::Unavailable(VaultWhy::NoPersistentStorage));
}

#[test]
fn a_second_stick_with_luna_data_does_not_win_over_the_boot_ventoy() {
    // A label names one device (`/dev/disk/by-label/*` links to one partition), so the second stick carries LUNADATA.
    let f = Fake::new("two-sticks");
    f.disk("sdb", &[("sdb1", Some("Ventoy"))]);
    f.disk("sdc", &[("sdc1", Some("LUNADATA"))]);
    f.uuid("1A2B-3C4D", "sdb1");
    f.cmdline("archisosearchuuid=1A2B-3C4D");
    assert_eq!(locate(&f.roots()), found(&f, "sdb1", Kind::Ventoy));
}

#[test]
fn pxe_has_no_boot_device_and_no_vault() {
    let f = Fake::new("pxe");
    f.disk("sdb", &[("sdb1", Some("LUNADATA"))]);
    f.cmdline("archiso_http_srv=http://192.0.2.1/ archisobasedir=arch");
    assert_eq!(locate(&f.roots()), Location::Unavailable(VaultWhy::NoBootDevice));
}

#[test]
fn a_boot_stick_without_the_ventoy_or_luna_partition_has_no_storage() {
    let f = Fake::new("no-storage");
    f.disk("sdb", &[("sdb1", Some("ARCHISO")), ("sdb2", None)]);
    f.uuid("1A2B-3C4D", "sdb1");
    f.cmdline("archisosearchuuid=1A2B-3C4D");
    assert_eq!(locate(&f.roots()), Location::Unavailable(VaultWhy::NoPersistentStorage));
}

#[test]
fn an_uuid_with_path_characters_is_refused_before_any_lookup() {
    let f = Fake::new("bad-uuid");
    f.disk("sdb", &[("sdb1", Some("Ventoy"))]);
    f.cmdline("archisosearchuuid=../../sdb1");
    assert_eq!(locate(&f.roots()), Location::Unavailable(VaultWhy::NoBootDevice));
}

#[test]
fn archisodevice_names_the_partition_directly() {
    let f = Fake::new("archisodevice");
    f.disk("sdb", &[("sdb1", Some("ARCHISO")), ("sdb2", Some("LUNADATA"))]);
    f.cmdline("archisodevice=/dev/sdb1");
    assert_eq!(locate(&f.roots()), found(&f, "sdb2", Kind::LunaData));
}

//! Finds the partition of the vault by ID, never by scanning the disks. The chain: the kernel command line
//! (`archisosearchuuid=` or `archisodevice=`) → the device of that UUID under `/dev/disk/by-uuid` → its parent disk
//! (sysfs). On Ventoy the ISO comes through `/dev/mapper/ventoy`: its slaves (sysfs) give the partition and the disk.
//! Then only the partitions of THAT disk are candidates: the Ventoy data partition (the boot partition, or the one
//! labelled `Ventoy`), or else the partition labelled `LUNADATA`. Anything else (PXE, no boot media, another stick)
//! is `Unavailable`. Read-only. The roots are injectable (`MOON_CMDLINE`, `MOON_DEV`, `MOON_SYSFS`) for the tests.

use crate::core::VaultWhy;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(test)]
#[path = "locate/tests.rs"]
mod tests;

/// Where the files of the boot chain are: the command line, the `dev` and `sys` trees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    pub cmdline: PathBuf,
    pub dev: PathBuf,
    pub sysfs: PathBuf,
}

impl Roots {
    /// The real system (`/proc/cmdline`, `/dev`, `/sys`), with `MOON_CMDLINE`, `MOON_DEV` and `MOON_SYSFS` overriding
    /// each one (tests only).
    pub fn from_env() -> Roots {
        let pick = |var: &str, default: &str| std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(default));
        Roots {
            cmdline: pick("MOON_CMDLINE", "/proc/cmdline"),
            dev: pick("MOON_DEV", "/dev"),
            sysfs: pick("MOON_SYSFS", "/sys"),
        }
    }
}

/// Which layout holds the vault: the Ventoy data partition, or a LUNADATA partition (`scripts/flash.sh`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ventoy,
    LunaData,
}

/// The located storage: the partition's device path (`/dev/sdb2`), or why there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Found { partition: PathBuf, kind: Kind },
    Unavailable(VaultWhy),
}

pub fn locate(roots: &Roots) -> Location {
    let cmdline = fs::read_to_string(&roots.cmdline).unwrap_or_default();
    let Some((disk, boot_part)) = boot_disk(roots, &cmdline) else {
        return Location::Unavailable(VaultWhy::NoBootDevice);
    };
    let parts = partitions_of(roots, &disk);
    let found = |name: &str, kind| Location::Found { partition: roots.dev.join(name), kind };
    // 1. The Ventoy partition: the boot one when it is labelled so, else the only Ventoy-labelled one of the disk.
    if let Some(boot) = boot_part.as_deref().filter(|b| has_label(roots, "Ventoy", b)) {
        return found(boot, Kind::Ventoy);
    }
    let ventoy: Vec<&String> = parts.iter().filter(|p| has_label(roots, "Ventoy", p)).collect();
    if let [only] = ventoy.as_slice() {
        return found(only, Kind::Ventoy);
    }
    // 2. A LUNADATA partition, when it is the only one of the disk.
    let luna: Vec<&String> = parts.iter().filter(|p| has_label(roots, "LUNADATA", p)).collect();
    if let [only] = luna.as_slice() {
        return found(only, Kind::LunaData);
    }
    Location::Unavailable(VaultWhy::NoPersistentStorage)
}

/// The disk the system booted from, and the partition the ISO is on when it is known. None: no ID on the command
/// line and no Ventoy node (PXE, or a boot the chain cannot follow).
fn boot_disk(roots: &Roots, cmdline: &str) -> Option<(String, Option<String>)> {
    if let Some(uuid) = cmdline_value(cmdline, "archisosearchuuid=") {
        if uuid.is_empty() || !uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            return None;
        }
        let dev = fs::canonicalize(roots.dev.join("disk/by-uuid").join(uuid)).ok()?;
        return disk_of_node(roots, &dev);
    }
    if let Some(dev_name) = cmdline_value(cmdline, "archisodevice=").and_then(|d| d.strip_prefix("/dev/")) {
        if dev_name.is_empty() || dev_name.contains('/') {
            return None;
        }
        return disk_of_name(roots, dev_name);
    }
    let node = fs::canonicalize(roots.dev.join("mapper/ventoy")).ok()?;
    disk_of_node(roots, &node)
}

/// The disk of a device node: a dm node (Ventoy) through its slaves, else the partition's parent.
fn disk_of_node(roots: &Roots, node: &Path) -> Option<(String, Option<String>)> {
    let name = node.file_name()?.to_str()?.to_string();
    disk_of_name(roots, &name)
}

fn disk_of_name(roots: &Roots, name: &str) -> Option<(String, Option<String>)> {
    if name.starts_with("dm-") {
        let slaves = fs::read_dir(roots.sysfs.join("block").join(name).join("slaves")).ok()?;
        let mut disks = Vec::new();
        for slave in slaves.flatten() {
            let slave = slave.file_name().to_str()?.to_string();
            disks.push(disk_and_part(roots, &slave)?);
        }
        let first = disks.first()?.clone();
        // Every slave must sit on one disk; a mapping across two sticks is refused.
        if disks.iter().any(|d| d.0 != first.0) {
            return None;
        }
        return Some(first);
    }
    disk_and_part(roots, name)
}

/// A partition's disk and its own name; a whole disk is its own disk with no partition.
fn disk_and_part(roots: &Roots, name: &str) -> Option<(String, Option<String>)> {
    match partition_parent(roots, name) {
        Some(disk) => Some((disk, Some(name.to_string()))),
        None => Some((name.to_string(), None)),
    }
}

/// The parent disk of a partition (sysfs: `class/block/<name>` resolves into the disk's folder). None for a disk.
fn partition_parent(roots: &Roots, name: &str) -> Option<String> {
    let node = fs::canonicalize(roots.sysfs.join("class/block").join(name)).ok()?;
    if !node.join("partition").exists() {
        return None;
    }
    Some(node.parent()?.file_name()?.to_str()?.to_string())
}

/// The partitions of one disk, found among the block devices (never a scan of `/dev`).
fn partitions_of(roots: &Roots, disk: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(roots.sysfs.join("class/block")) else { return Vec::new() };
    let mut parts: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|name| partition_parent(roots, name).as_deref() == Some(disk))
        .collect();
    parts.sort();
    parts
}

/// True when `/dev/disk/by-label/<label>` resolves to this partition.
fn has_label(roots: &Roots, label: &str, part: &str) -> bool {
    fs::canonicalize(roots.dev.join("disk/by-label").join(label))
        .ok()
        .map(|p| p.file_name().and_then(|n| n.to_str()) == Some(part))
        .unwrap_or(false)
}

/// The value of a `key=value` word on the kernel command line.
fn cmdline_value<'a>(cmdline: &'a str, key: &str) -> Option<&'a str> {
    cmdline.split_whitespace().find_map(|w| w.strip_prefix(key))
}

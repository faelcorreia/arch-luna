//! The archive of the vault: a tar of the four allowed paths under a root (`/` on the device; a temp dir in tests).
//! Save builds it in memory. Restore is two passes over the decrypted bytes: the first checks every entry (only the
//! allowed prefixes; no absolute path, no `..`, no device file, no hard link, no symlink at all: none of the four trees
//! needs one), and only when all pass does the second pass write anything. Nothing is written from a refused archive.
//! `check` is also the last step of `build`: a save never writes an archive that restore would refuse.

use crate::core::VaultError;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use tar::{Archive, Builder, EntryType};
use zeroize::Zeroizing;

#[cfg(test)]
#[path = "archive/tests.rs"]
mod tests;

/// The only paths the vault saves and restores, relative to the root.
pub const ALLOWED: [&str; 4] = [
    "etc/NetworkManager/system-connections",
    "root/.config/Moonlight Game Streaming Project",
    "var/lib/bluetooth",
    "root/.config/luna",
];

/// The tar of the allowed paths that exist under `root`. A path missing on this system is skipped (an old archive
/// without `root/.config/luna` opens, and a new one saves without it). A symlink in those paths is not followed; it
/// is stored as a link, and `check` then refuses the whole save (`Refused`), so no unopenable file is written.
pub fn build(root: &Path) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    let mut builder = Builder::new(Vec::new());
    builder.follow_symlinks(false);
    for rel in ALLOWED {
        let src = root.join(rel);
        let meta = match fs::symlink_metadata(&src) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return Err(VaultError::Io),
        };
        let added = if meta.is_dir() { builder.append_dir_all(rel, &src) } else { builder.append_path_with_name(&src, rel) };
        added.map_err(|_| VaultError::Io)?;
    }
    builder.finish().map_err(|_| VaultError::Io)?;
    let bytes = builder.into_inner().map_err(|_| VaultError::Io)?;
    check(&bytes)?;
    Ok(Zeroizing::new(bytes))
}

/// Restores the entries of a decrypted archive under `root`. Any refused entry refuses the whole archive, and then
/// nothing has been written. A tar that does not parse is a wrong password or a damaged file (`WrongPassword`).
pub fn restore(tar: &[u8], root: &Path) -> Result<(), VaultError> {
    check(tar)?;
    let mut archive = Archive::new(tar);
    for entry in archive.entries().map_err(|_| VaultError::WrongPassword)? {
        let mut entry = entry.map_err(|_| VaultError::WrongPassword)?;
        let rel = entry_rel(&entry)?;
        if allowed_prefix(&rel).is_none() {
            continue;
        }
        let target = root.join(&rel);
        ensure_no_link_on_path(root, &rel)?;
        match entry.header().entry_type() {
            EntryType::Directory => fs::create_dir_all(&target).map_err(|_| VaultError::Io)?,
            EntryType::Regular | EntryType::Continuous => {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(|_| VaultError::Io)?;
                }
                let mode = mode_of(&entry);
                write_file(&target, &mut entry, mode)?;
            }
            // Symlinks and hard links were refused by `check`: nothing else is restored.
            _ => return Err(VaultError::Refused),
        }
    }
    Ok(())
}

/// Pass one: every entry is checked, nothing is written. Also run by `build` on what it made, and by the vault owner
/// before it accepts a password (a password whose padding happens to pass is not enough: the bytes must be an archive).
pub(super) fn check(tar: &[u8]) -> Result<(), VaultError> {
    let mut archive = Archive::new(tar);
    for entry in archive.entries().map_err(|_| VaultError::WrongPassword)? {
        let entry = entry.map_err(|_| VaultError::WrongPassword)?;
        let rel = entry_rel(&entry)?;
        if rel.as_os_str().is_empty() && entry.header().entry_type() == EntryType::Directory {
            continue;
        }
        if allowed_prefix(&rel).is_none() {
            // A directory above an allowed path (`etc`, `root/.config`) is harmless: it is not restored.
            if entry.header().entry_type() == EntryType::Directory && ALLOWED.iter().any(|a| Path::new(a).starts_with(&rel)) {
                continue;
            }
            return Err(VaultError::Refused);
        }
        match entry.header().entry_type() {
            EntryType::Directory | EntryType::Regular | EntryType::Continuous => {}
            // Symlinks, hard links, device files, FIFOs and anything else are refused.
            _ => return Err(VaultError::Refused),
        }
    }
    Ok(())
}

/// The entry's path, checked: relative, made of normal components only. An empty path is the root of the archive
/// (`./`, which `tar -C dir .` writes first): the caller skips it when it is a folder and refuses it otherwise.
fn entry_rel(entry: &tar::Entry<'_, &[u8]>) -> Result<PathBuf, VaultError> {
    let path = entry.path().map_err(|_| VaultError::Refused)?;
    let mut rel = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => rel.push(part),
            Component::CurDir => {}
            _ => return Err(VaultError::Refused),
        }
    }
    Ok(rel)
}

/// The allowed prefix this path falls under, or None.
fn allowed_prefix(rel: &Path) -> Option<&'static str> {
    ALLOWED.iter().copied().find(|a| rel.starts_with(a))
}

/// Refuses a target whose existing path (from the root down) has a symlink: writes never follow a link.
fn ensure_no_link_on_path(root: &Path, rel: &Path) -> Result<(), VaultError> {
    let mut at = root.to_path_buf();
    for part in rel.components() {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(VaultError::Refused),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err(VaultError::Io),
        }
    }
    Ok(())
}

/// The mode the archive asks for, without setuid, setgid, sticky and any group or other write bit (`0o755` at most;
/// NetworkManager's `0600` profiles pass unchanged).
fn mode_of(entry: &tar::Entry<'_, &[u8]>) -> u32 {
    entry.header().mode().unwrap_or(0o600) & 0o755
}

fn write_file(target: &Path, from: &mut impl io::Read, mode: u32) -> Result<(), VaultError> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(target)
        .map_err(|_| VaultError::Io)?;
    io::copy(from, &mut file).map_err(|_| VaultError::WrongPassword)?;
    file.flush().map_err(|_| VaultError::Io)?;
    fs::set_permissions(target, fs::Permissions::from_mode(mode)).map_err(|_| VaultError::Io)
}

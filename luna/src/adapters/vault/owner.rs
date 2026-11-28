//! The vault owner: the thread that reads and writes `moonlight/conf.tar.enc` on the boot pendrive. The pendrive is
//! mounted only while a request runs (`moon-usb up <partition>`, then `moon-usb down`, which also syncs), both with a
//! time limit (`adapters/timed.rs`). Behind the `Vault` trait, so the loop is tested with a fake (`vault/tests.rs`).
//! The password arrives in the request and is only used for the key; it is never logged, put in argv or written.
//! Answers: `Event::Vault` / `Event::VaultFailed` (refresh), `Event::VaultOpened`, `Event::SettingsSaved` /
//! `Event::VaultFailed` (save), `Event::Vault(None)` / `Event::VaultFailed` (delete).

use super::archive;
use super::format;
use super::pad_keys;
use super::locate::{self, Kind, Location, Roots};
use crate::adapters::timed;
use crate::core::{Event, Request, Secret, VaultError, VaultState};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// The vault file, inside the pendrive's `moonlight` folder, and its two companions.
pub const DIR: &str = "moonlight";
pub const FILE: &str = "conf.tar.enc";
pub const TMP: &str = "conf.tar.enc.tmp";
pub const BAK: &str = "conf.tar.enc.bak";
/// Mounting and unmounting (with the sync) are quick; a stuck mount must not hold the owner for long.
const MOUNT_LIMIT: Duration = Duration::from_secs(15);
/// One mount at a time: the vault and the diagnostics report both use `/mnt/usb`, from their own threads.
static MOUNT: Mutex<()> = Mutex::new(());

/// `moon_usb`: the `moon-usb` script (a bare name is looked up in PATH). `root`: where the settings are read from
/// and restored to (`/` on the device; `MOON_ROOT` in tests). `roots`: the boot-chain roots (`locate.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub moon_usb: String,
    pub root: PathBuf,
    pub roots: Roots,
}

impl Settings {
    /// The real settings: `MOON_ROOT` (default `/`) and the roots of `Roots::from_env`.
    pub fn from_env(moon_usb: String) -> Settings {
        let root = std::env::var_os("MOON_ROOT").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
        Settings { moon_usb, root, roots: Roots::from_env() }
    }
}

/// What the owner does with the vault. `Real` is the pendrive; the tests use a fake.
pub trait Vault: Send {
    /// Whether `conf.tar.enc` is on the located pendrive. `Err(Unavailable)` when there is no storage.
    fn exists(&mut self) -> Result<bool, VaultError>;
    /// Decrypts the file in memory and restores its allowed entries under the root.
    fn open(&mut self, password: &Secret) -> Result<(), VaultError>;
    /// Decrypts the file in memory only: the password is right, and nothing is restored.
    fn check(&mut self, password: &Secret) -> Result<(), VaultError>;
    /// Where the file is, for the save explanation: the partition and its layout. None without storage.
    fn place(&self) -> Option<String>;
    /// Writes the current settings: `.tmp`, sync, copy to `.bak`, rename. With `create` (the first save, no file yet) it
    /// is refused with `Exists` when a file is there: a save never replaces a vault it did not read.
    fn save(&mut self, password: &Secret, create: bool) -> Result<(), VaultError>;
    /// Removes the three files (no password). Only on the located pendrive.
    fn delete(&mut self) -> Result<(), VaultError>;
}

/// The real vault: the pendrive through `moon-usb`, the files through `std::fs`.
pub struct Real {
    pub settings: Settings,
}

impl Real {
    /// Mounts the located partition, runs `work` on the mount point, and unmounts it whatever `work` answered.
    fn with_mount<T>(&self, work: impl FnOnce(&Path) -> Result<T, VaultError>) -> Result<T, VaultError> {
        let _one_at_a_time = MOUNT.lock().unwrap_or_else(PoisonError::into_inner);
        let mount = self.mount()?;
        let answer = work(&mount);
        if timed::status(&self.settings.moon_usb, &["down"], MOUNT_LIMIT).is_err() {
            eprintln!("luna: vault: the pendrive did not unmount cleanly");
        }
        answer
    }

    /// `moon-usb up <partition>`: the mount point it prints. The partition comes from the locator, never from input.
    fn mount(&self) -> Result<PathBuf, VaultError> {
        let partition = match locate::locate(&self.settings.roots) {
            Location::Found { partition, .. } => partition,
            Location::Unavailable(why) => return Err(VaultError::Unavailable(why)),
        };
        let part = partition.to_str().ok_or(VaultError::Mount)?;
        let out = timed::output(&self.settings.moon_usb, &["up", part], MOUNT_LIMIT).map_err(|_| VaultError::Mount)?;
        let mount = PathBuf::from(out.trim());
        if !mount.is_absolute() {
            return Err(VaultError::Mount);
        }
        Ok(mount)
    }
}

impl Vault for Real {
    fn exists(&mut self) -> Result<bool, VaultError> {
        self.with_mount(|dir| file_present(&dir.join(DIR).join(FILE)))
    }

    fn open(&mut self, password: &Secret) -> Result<(), VaultError> {
        let root = self.settings.root.clone();
        self.with_mount(|dir| {
            let data = fs::read(dir.join(DIR).join(FILE)).map_err(|_| VaultError::Io)?;
            let plain = format::decrypt(&data, password)?;
            archive::restore(&plain, &root)?;
            pad_keys::enforce(&root)
        })
    }

    fn check(&mut self, password: &Secret) -> Result<(), VaultError> {
        self.with_mount(|dir| {
            let data = fs::read(dir.join(DIR).join(FILE)).map_err(|_| VaultError::Io)?;
            verify(&data, password)
        })
    }

    fn place(&self) -> Option<String> {
        match locate::locate(&self.settings.roots) {
            Location::Found { partition, kind } => {
                let layout = match kind {
                    Kind::Ventoy => "Ventoy",
                    Kind::LunaData => "LUNADATA",
                };
                Some(format!("{} ({layout})", partition.display()))
            }
            Location::Unavailable(_) => None,
        }
    }

    fn save(&mut self, password: &Secret, create: bool) -> Result<(), VaultError> {
        let root = self.settings.root.clone();
        self.with_mount(|dir| {
            refuse_overwrite(&dir.join(DIR).join(FILE), create)?;
            let plain = archive::build(&root)?;
            let sealed = format::encrypt(&plain, password)?;
            write_atomic(&dir.join(DIR), &sealed)
        })
    }

    fn delete(&mut self) -> Result<(), VaultError> {
        self.with_mount(|dir| {
            let folder = dir.join(DIR);
            for name in [FILE, BAK, TMP] {
                match fs::remove_file(folder.join(name)) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => return Err(VaultError::Io),
                }
            }
            sync_dir(&folder)
        })
    }
}

/// Whether a file (or a link) is at `path`. Only "not there" is `false`; any other error is `Io`, never a guess.
fn file_present(path: &Path) -> Result<bool, VaultError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(VaultError::Io),
    }
}

/// A first save (`create`) refuses to write over a file that is already there.
pub(super) fn refuse_overwrite(path: &Path, create: bool) -> Result<(), VaultError> {
    if create && file_present(path)? {
        return Err(VaultError::Exists);
    }
    Ok(())
}

/// The check of a password: the file decrypts and the bytes are an archive (`archive::check`). Nothing is restored.
/// A wrong password whose padding happens to pass fails here, not later at the save that would write the file.
pub(super) fn verify(data: &[u8], password: &Secret) -> Result<(), VaultError> {
    let plain = format::decrypt(data, password)?;
    archive::check(&plain)
}

/// `.tmp` written and synced, the current file copied to `.bak`, then the rename: a power cut leaves either the old
/// or the new file whole, never half of one.
fn write_atomic(folder: &Path, sealed: &[u8]) -> Result<(), VaultError> {
    fs::create_dir_all(folder).map_err(|_| VaultError::Io)?;
    let tmp = folder.join(TMP);
    let current = folder.join(FILE);
    let result = (|| {
        let mut file = fs::File::create(&tmp).map_err(|_| VaultError::Io)?;
        file.write_all(sealed).map_err(|_| VaultError::Io)?;
        file.sync_all().map_err(|_| VaultError::Io)?;
        if current.exists() {
            fs::copy(&current, folder.join(BAK)).map_err(|_| VaultError::Io)?;
            fs::File::open(folder.join(BAK)).and_then(|f| f.sync_all()).map_err(|_| VaultError::Io)?;
        }
        fs::rename(&tmp, &current).map_err(|_| VaultError::Io)?;
        sync_dir(folder)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn sync_dir(folder: &Path) -> Result<(), VaultError> {
    fs::File::open(folder).and_then(|d| d.sync_all()).map_err(|_| VaultError::Io)
}

/// Starts the owner thread. Requests go to the returned sender; the events come back on the receiver.
pub fn spawn(settings: Settings) -> (Sender<Request>, Receiver<Event>) {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    let fallback = ev_tx.clone();
    let spawned = thread::Builder::new().name("luna-vault".into()).spawn(move || {
        let mut vault = Real { settings };
        serve(&mut vault, &req_rx, &ev_tx);
    });
    if let Err(e) = spawned {
        // No thread means no answer to a refresh: the first screen would wait for ever. The failure is the answer.
        eprintln!("luna: vault thread: {e}");
        let _ = fallback.send(Event::VaultFailed(VaultError::Io));
    }
    (req_tx, ev_rx)
}

/// Answers each request in order until the requests are closed or the core is gone. Other owners' requests are
/// ignored. A password is dropped (and wiped) when its request ends.
pub fn serve(vault: &mut dyn Vault, jobs: &Receiver<Request>, out: &Sender<Event>) {
    while let Ok(req) = jobs.recv() {
        let event = match req {
            Request::VaultRefresh => {
                let state = match vault.exists() {
                    Ok(true) => Event::Vault(VaultState::Locked),
                    Ok(false) => Event::Vault(VaultState::None),
                    Err(VaultError::Unavailable(why)) => Event::Vault(VaultState::Unavailable(why)),
                    Err(e) => Event::VaultFailed(e),
                };
                if out.send(state).is_err() {
                    return;
                }
                match vault.place() {
                    Some(place) => Event::VaultPlace(place),
                    None => continue,
                }
            }
            Request::VaultOpen { password } => Event::VaultOpened(vault.open(&password)),
            Request::VaultCheck { password } => Event::VaultChecked(vault.check(&password)),
            Request::VaultSave { password, create } => match vault.save(&password, create) {
                Ok(()) => Event::SettingsSaved,
                Err(e) => Event::VaultFailed(e),
            },
            Request::VaultDelete => match vault.delete() {
                Ok(()) => Event::Vault(VaultState::None),
                Err(e) => Event::VaultFailed(e),
            },
            _ => continue,
        };
        if out.send(event).is_err() {
            return;
        }
    }
}

/// Writes `body` as `name` at the root of the located pendrive (the diagnostics report, `adapters/diag.rs`): mount,
/// write, sync, unmount. The partition is the locator's, never a scan; no storage is `Unavailable`.
pub fn save_file(moon_usb: &str, roots: &Roots, name: &str, body: &[u8]) -> Result<(), VaultError> {
    with_stick(moon_usb, roots, |dir| {
        let mut file = fs::File::create(dir.join(name)).map_err(|_| VaultError::Io)?;
        file.write_all(body).map_err(|_| VaultError::Io)?;
        file.sync_all().map_err(|_| VaultError::Io)
    })
}

/// Mounts the located pendrive for `work` (the mount point it gets), one mount at a time, and unmounts it after.
/// The diagnostics owner uses it for the reports and the support logs (`adapters/diag/support.rs`).
pub fn with_stick<T>(moon_usb: &str, roots: &Roots, work: impl FnOnce(&Path) -> Result<T, VaultError>) -> Result<T, VaultError> {
    let settings = Settings { moon_usb: moon_usb.to_string(), root: PathBuf::from("/"), roots: roots.clone() };
    Real { settings }.with_mount(work)
}

/// The kind of the located storage, for the System screen's boot mode (`adapters/diag.rs`).
pub fn located_kind(roots: &Roots) -> Option<Kind> {
    match locate::locate(roots) {
        Location::Found { kind, .. } => Some(kind),
        Location::Unavailable(_) => None,
    }
}

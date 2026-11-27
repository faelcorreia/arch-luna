//! The vault against the real `openssl` (item 17). The file Luna writes must open with
//! `openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000`, and a file made by openssl must open in Luna. The password
//! reaches openssl on its stdin (`-pass stdin`), never in argv. Skipped with a message when `openssl` is not installed.
//! The pendrive is a fake tree (cmdline, dev and sysfs) and `moon-usb` is a stub script that records the partition it
//! was given and prints a mount folder of the test. Run in the dev container with `openssl` installed.

use luna::adapters::vault::locate::Roots;
use luna::adapters::vault::owner::{Real, Settings, Vault, BAK, FILE, TMP};
use luna::core::{Secret, VaultError};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A test folder that is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("luna-vault-it-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn openssl_available() -> bool {
    Command::new("openssl").arg("version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Writes `data` to `stdin` of `program args`, and returns its stdout. The password is only ever on a pipe.
fn pipe_run(program: &str, args: &[&str], stdin: &[u8]) -> Result<Vec<u8>, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    child.stdin.take().unwrap().write_all(stdin).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

/// `openssl enc -d` of a file with the password on stdin: the plaintext tar.
fn openssl_decrypt(file: &Path, password: &str) -> Result<Vec<u8>, String> {
    let file = file.to_str().unwrap();
    pipe_run(
        "openssl",
        &["enc", "-d", "-aes-256-cbc", "-pbkdf2", "-iter", "600000", "-pass", "stdin", "-in", file],
        password.as_bytes(),
    )
}

/// `openssl enc -e` of plaintext with the password on stdin, to `out`.
fn openssl_encrypt(plain: &Path, out: &Path, password: &str) -> Result<(), String> {
    let plain = plain.to_str().unwrap();
    let out_s = out.to_str().unwrap();
    pipe_run(
        "openssl",
        &["enc", "-e", "-aes-256-cbc", "-pbkdf2", "-iter", "600000", "-pass", "stdin", "-in", plain, "-out", out_s],
        password.as_bytes(),
    )
    .map(|_| ())
}

/// The fake pendrive: sdb1 (Ventoy, the boot partition, found by UUID) and sdb2 (no label), on one disk.
struct Pendrive {
    roots: Roots,
    mount: PathBuf,
    log: PathBuf,
    moon_usb: PathBuf,
}

impl Pendrive {
    fn new(dir: &Scratch) -> Pendrive {
        let base = dir.path();
        let roots = Roots { cmdline: base.join("cmdline"), dev: base.join("dev"), sysfs: base.join("sys") };
        for d in ["dev/disk/by-uuid", "dev/disk/by-label", "sys/class/block", "sys/devices/fake/sdb/sdb1", "sys/devices/fake/sdb/sdb2", "mnt"] {
            fs::create_dir_all(base.join(d)).unwrap();
        }
        fs::write(base.join("cmdline"), "archisosearchuuid=AAAA-1111 quiet").unwrap();
        fs::write(base.join("dev/sdb1"), "").unwrap();
        fs::write(base.join("dev/sdb2"), "").unwrap();
        fs::write(base.join("sys/devices/fake/sdb/sdb1/partition"), "1\n").unwrap();
        fs::write(base.join("sys/devices/fake/sdb/sdb2/partition"), "1\n").unwrap();
        let link = |target: &str, at: PathBuf| std::os::unix::fs::symlink(target, at).unwrap();
        link("../../sdb1", base.join("dev/disk/by-uuid/AAAA-1111"));
        // The Ventoy partition is the boot one (sdb1); sdb2 is another partition of the same stick, unlabelled.
        link("../../sdb1", base.join("dev/disk/by-label/Ventoy"));
        link("../../devices/fake/sdb/sdb1", base.join("sys/class/block/sdb1"));
        link("../../devices/fake/sdb/sdb2", base.join("sys/class/block/sdb2"));
        link("../../devices/fake/sdb", base.join("sys/class/block/sdb"));
        // The stub: records the partition it was asked to mount, and prints the mount folder.
        let log = base.join("moon-usb.log");
        let moon_usb = base.join("moon-usb");
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = up ]; then echo \"$2\" > '{}'; echo '{}'; fi\nexit 0\n",
            log.display(),
            base.join("mnt").display()
        );
        fs::write(&moon_usb, script).unwrap();
        fs::set_permissions(&moon_usb, fs::Permissions::from_mode(0o755)).unwrap();
        Pendrive { roots, mount: base.join("mnt"), log, moon_usb }
    }

    fn vault(&self, root: &Path) -> Real {
        Real { settings: Settings { moon_usb: self.moon_usb.to_str().unwrap().into(), root: root.to_path_buf(), roots: self.roots.clone() } }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.mount.join("moonlight").join(name)
    }
}

/// A settings tree under `root` with the four allowed paths.
fn settings_tree(root: &Path, marker: &str) {
    let put = |rel: &str, body: &str| {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    };
    put("etc/NetworkManager/system-connections/Casa.nmconnection", &format!("[wifi]\nssid=Casa {marker}\n"));
    put("root/.config/Moonlight Game Streaming Project/Moonlight.conf", &format!("hosts={marker}\n"));
    put("var/lib/bluetooth/AA/info", "[General]\n");
    put("root/.config/luna/prefs.toml", &format!("lang = \"{marker}\"\n"));
}

#[test]
fn a_file_luna_writes_opens_with_openssl() {
    if !openssl_available() {
        eprintln!("skipped: openssl is not installed");
        return;
    }
    let dir = Scratch::new("luna-writes");
    let root = dir.path().join("root");
    settings_tree(&root, "first");
    let pendrive = Pendrive::new(&dir);
    let vault = pendrive.vault(&root);
    let mut vault = vault;
    assert!(!vault.exists().unwrap(), "no file before the first save");
    vault.save(&Secret::new("correct horse"), true).unwrap();
    assert_eq!(
        vault.save(&Secret::new("correct horse"), true),
        Err(VaultError::Exists),
        "a first save never writes over the file it found"
    );
    assert!(vault.exists().unwrap());
    assert_eq!(fs::read_to_string(&pendrive.log).unwrap().trim(), pendrive.roots.dev.join("sdb1").to_str().unwrap(), "the exact partition is mounted");

    let plain = openssl_decrypt(&pendrive.file(FILE), "correct horse").expect("openssl opens the Luna file");
    let mut names = Vec::new();
    tar::Archive::new(plain.as_slice()).entries().unwrap().for_each(|e| names.push(e.unwrap().path().unwrap().display().to_string()));
    assert!(names.iter().any(|n| n == "etc/NetworkManager/system-connections/Casa.nmconnection"), "{names:?}");
    assert!(names.iter().any(|n| n.starts_with("root/.config/luna")), "{names:?}");
    assert!(!names.iter().any(|n| n.starts_with("etc/hostname")));
}

#[test]
fn a_file_made_by_openssl_opens_in_luna() {
    if !openssl_available() {
        eprintln!("skipped: openssl is not installed");
        return;
    }
    let dir = Scratch::new("openssl-made");
    let src = dir.path().join("src");
    settings_tree(&src, "from-openssl");
    let plain_tar = dir.path().join("plain.tar");
    let status = Command::new("tar").arg("-C").arg(&src).arg("-cf").arg(&plain_tar).arg(".").status().unwrap();
    assert!(status.success());
    // The archive has entries under "./"; the restore reads them as the allowed paths the same way.
    let pendrive = Pendrive::new(&dir);
    let target = dir.path().join("target");
    fs::create_dir_all(target.join("x")).unwrap();
    let encrypted = dir.path().join("openssl.tar.enc");
    openssl_encrypt(&plain_tar, &encrypted, "pw-openssl").unwrap();
    fs::create_dir_all(pendrive.mount.join("moonlight")).unwrap();
    fs::copy(&encrypted, pendrive.file(FILE)).unwrap();
    let mut vault = pendrive.vault(&target);
    vault.open(&Secret::new("pw-openssl")).expect("Luna opens the openssl file");
    assert_eq!(
        fs::read_to_string(target.join("etc/NetworkManager/system-connections/Casa.nmconnection")).unwrap(),
        "[wifi]\nssid=Casa from-openssl\n"
    );
}

#[test]
fn a_wrong_password_fails_cleanly_and_restores_nothing() {
    if !openssl_available() {
        eprintln!("skipped: openssl is not installed");
        return;
    }
    let dir = Scratch::new("wrong");
    let root = dir.path().join("root");
    settings_tree(&root, "w");
    let pendrive = Pendrive::new(&dir);
    let mut vault = pendrive.vault(&root);
    vault.save(&Secret::new("right"), true).unwrap();
    let target = dir.path().join("target");
    fs::create_dir_all(&target).unwrap();
    let mut other = pendrive.vault(&target);
    assert_eq!(other.open(&Secret::new("wrong")), Err(VaultError::WrongPassword));
    assert!(!target.join("etc").exists(), "a wrong password writes nothing");
}

#[test]
fn dot_dot_and_absolute_entries_are_refused() {
    if !openssl_available() {
        eprintln!("skipped: openssl is not installed");
        return;
    }
    let dir = Scratch::new("refused");
    let plain = dir.path().join("evil.tar");
    // A tar with a `..` entry and an absolute one, written with the `tar` crate's raw header (the tar command refuses
    // to make them).
    let mut bytes = raw_header("var/lib/bluetooth/../../../escape", b"x");
    bytes.extend(raw_header("/var/lib/bluetooth/abs", b"x"));
    bytes.extend_from_slice(&[0u8; 1024]);
    fs::write(&plain, &bytes).unwrap();
    let pendrive = Pendrive::new(&dir);
    let encrypted = dir.path().join("evil.enc");
    openssl_encrypt(&plain, &encrypted, "pw").unwrap();
    fs::create_dir_all(pendrive.mount.join("moonlight")).unwrap();
    fs::copy(&encrypted, pendrive.file(FILE)).unwrap();
    let target = dir.path().join("target");
    fs::create_dir_all(&target).unwrap();
    let mut vault = pendrive.vault(&target);
    assert_eq!(vault.open(&Secret::new("pw")), Err(VaultError::Refused));
    assert!(!dir.path().join("escape").exists());
    assert!(!target.join("var").exists());
}

/// One tar entry as raw bytes: a regular file with the given name, written as the header bytes say.
fn raw_header(name: &str, body: &[u8]) -> Vec<u8> {
    let mut h = tar::Header::new_old();
    h.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
    h.set_entry_type(tar::EntryType::Regular);
    h.set_mode(0o600);
    h.set_size(body.len() as u64);
    h.set_cksum();
    let mut out = h.as_bytes().to_vec();
    out.extend_from_slice(body);
    out.resize(out.len().div_ceil(512) * 512, 0);
    out
}

#[test]
fn save_keeps_the_previous_version_in_bak_and_delete_removes_the_three_files_only() {
    if !openssl_available() {
        eprintln!("skipped: openssl is not installed");
        return;
    }
    let dir = Scratch::new("bak-delete");
    let root = dir.path().join("root");
    settings_tree(&root, "one");
    let pendrive = Pendrive::new(&dir);
    let mut vault = pendrive.vault(&root);
    vault.save(&Secret::new("pw"), true).unwrap();
    let first = fs::read(pendrive.file(FILE)).unwrap();
    settings_tree(&root, "two");
    vault.save(&Secret::new("pw"), false).unwrap();
    assert_eq!(fs::read(pendrive.file(BAK)).unwrap(), first, ".bak keeps the previous file");
    assert!(!pendrive.file(TMP).exists(), "the .tmp is renamed away");
    let keep = pendrive.file("keep.txt");
    fs::write(&keep, "not ours").unwrap();
    vault.delete().unwrap();
    assert!(!pendrive.file(FILE).exists());
    assert!(!pendrive.file(BAK).exists());
    assert!(keep.exists(), "delete removes only the three files");
}

#[test]
fn a_pendrive_that_is_not_there_is_unavailable_not_an_error_panic() {
    let dir = Scratch::new("no-pendrive");
    let roots = Roots { cmdline: dir.path().join("cmdline"), dev: dir.path().join("dev"), sysfs: dir.path().join("sys") };
    fs::write(&roots.cmdline, "archiso_http_srv=http://192.0.2.1/").unwrap();
    let mut vault = Real { settings: Settings { moon_usb: "moon-usb-not-installed".into(), root: dir.path().into(), roots } };
    assert!(matches!(vault.exists(), Err(VaultError::Unavailable(_))));
    assert!(matches!(vault.open(&Secret::new("x")), Err(VaultError::Unavailable(_))));
}

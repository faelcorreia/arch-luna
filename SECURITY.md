# Security

This file records the security decisions of Arch Luna: why each one was made, what it protects, and what it does
not protect. It describes the code as of the commit that adds it. Where the code does not decide something, the
text says "to define". Where a fact was not confirmed, it says "to confirm". Design rules live in
[ARCH.md](ARCH.md); this file explains the reasons behind them.

## Threat model

- **The live system runs on a home LAN.** The ISO boots with NetworkManager, so it talks to the router, the other
  devices on the LAN, and the Moonlight host (the PC that runs the game). Any device on the same LAN can reach the
  laptop's open ports and can answer requests sent to it. See "Known gaps" for what is open.
- **The boot stick can be lost or stolen.** The stick carries the ISO and, optionally, the encrypted vault
  (`moonlight/conf.tar.enc`, see below). The vault is the only place where settings survive a reboot, so it is
  encrypted.
- **Physical access to the laptop is not defended.** The session runs as root, and tty1 logs in as root without a
  password (`iso/build.sh`, autologin). Whoever sits at the keyboard has root. This is accepted for phase 1 (see
  "The session runs as root").
- **Not in scope:** the PC that hosts Sunshine (the Moonlight host), the router, and the network outside the LAN.

## Encrypted vault on the pendrive

- **What is saved:** Wi-Fi profiles (`etc/NetworkManager/system-connections`), Bluetooth pairings
  (`var/lib/bluetooth`), Moonlight hosts and pairing (`root/.config/Moonlight Game Streaming Project`), and Luna's
  preferences (`root/.config/luna`). The list is in `ARCH.md`, "Hard requirement of the vault", and in
  `luna/src/adapters/vault/owner.rs`.
- **Format:** the same as `openssl enc -aes-256-cbc -pbkdf2 -iter 600000 -md sha256`: a `Salted__` header, an 8-byte
  salt, PBKDF2-HMAC-SHA256 with 600 000 rounds, and 32 bytes of key plus 16 of IV. The point is that the file opens on
  a PC with plain `openssl`, so it does not depend on Luna. Implemented in `luna/src/adapters/vault/format.rs`
  (dependencies: `aes`, `cbc`, `pbkdf2`, `sha2` in `luna/Cargo.toml`). The commands to open it are in `README.md`,
  "The password".
- **Password:** typed on Luna's on-screen keyboard at boot (`luna/src/core/vault/boot.rs`). It is kept in memory only,
  in a `Secret` that is wiped on drop (`luna/src/core/keyboard.rs`, `ARCH.md`). It never goes into argv, environment
  variables or a file. A new password is typed twice.
- **Plaintext:** the tar exists only in memory, in `Zeroizing` buffers. Nothing decrypted is written to the stick.
- **Forgotten password:** the configuration is lost. There is no recovery (`README.md`, "Forgotten password means
  lost configuration").
- **What is outside the vault:** the ISO itself, the Luna binary, `/etc/luna/config.toml` (installed by the build,
  read-only at runtime), and the diagnostic logs on the stick (no secret, see "Logs").
- **Writes:** `.tmp`, `sync`, copy to `.bak`, `rename`, `sync` of the folder (`ARCH.md`, "Implemented (item 17)"). A
  restore writes nothing until every entry has passed its check, and the archive refuses symlinks and hard links.
- **Not protected:** a weak password (PBKDF2 slows guessing, it does not stop a short one); the copies of the
  password typed on the keyboard that Slint keeps for drawing (`ARCH.md`, "Known debts"); and the data at rest after
  the stick is copied elsewhere.

## Finding the pendrive: ID, not scan

- The stick is located from the ISO's boot UUID (`archisosearchuuid=` or `archisodevice=` on the kernel command line)
  and the matching `/dev/disk/by-uuid` entry, then its parent disk through sysfs. Only partitions of that disk count.
  Without that, the partition labelled `LUNADATA` is used only if it is the only one on the disk. Implemented in
  `luna/src/adapters/vault/locate.rs`.
- The locator never scans every disk to look for a vault. A PXE boot (no stick) returns "unavailable" and the app
  runs without the vault (`ARCH.md`).
- The mount goes through `moon-usb` (`iso/build.sh`). Luna passes the partition the locator found. `moon-usb up`
  accepts any `/dev/` node on its command line; the only caller is Luna, which uses the locator's result (see
  "Known gaps").

## Moonlight identity and PIN pairing

- Luna's client identity (certificate, key and `uniqueid` in `Moonlight.conf`) is created by Moonlight. Luna does not
  generate it (`ARCH.md`, "Config and state").
- Pairing: Luna makes a 4-digit PIN from `/dev/urandom` (`luna/src/adapters/moonlight.rs`, `make_pin`; the clock is
  used only if `/dev/urandom` cannot be read). It runs `moonlight pair <host> --pin N` with the offscreen Qt platform
  (`PAIR_ENV`, item 44), so the PIN screen is the only window. The PIN is shown on the screen so the user can type it
  on the PC. After `pair_timeout_s` (default 120 s) the child is killed.
- The paired host's certificate (`srvcert`) is what identifies the host from then on. The `srvcert` is stored in
  `Moonlight.conf` (`ARCH.md`, "Config and state").
- Pairing logs and the support log never carry the PIN, the password or a certificate (`ARCH.md`, "Config and
  state", `luna-logs/`).

## Host certificate pinning for the app list

- The app list (`GET https://<host>:47984/applist`) is requested by Luna itself, with rustls and the `ring` provider.
  Luna does not run `moonlight list` (item 43).
- The server is trusted only when its certificate is byte for byte the `srvcert` of the paired host. The verifier
  is in `luna/src/adapters/applist/tls.rs` (`Pinned`, `verify_server_cert`). Moonlight's certificates are self-signed
  and carry no name, so there is no CA check and no host-name check; the pin replaces both.
- The request sends the client identity (`luna/src/adapters/applist/identity.rs`). The request has one deadline
  (`list_timeout_s`, 10 s).

## Support logs without secrets

- `luna-logs/<stamp>.txt` on the stick (`luna/src/adapters/diag/support.rs`) holds the time, the reason, the version,
  the system facts, the network block (`ip -br addr`, `ip route`, the probes of each host), and the tail of Luna's
  and Moonlight's logs (300 lines, 96 KiB each). At most 20 files and 256 KiB each.
- The file must not carry a password, a PIN or a certificate. The code does not filter the log tails, so this rests
  on what the programs print. "To confirm" on the Moonlight log tail: whether Moonlight ever prints the PIN or the
  key (not checked in this file).
- The support log contains IP addresses of the local network. It is not a secret, but it is personal data about the
  house network; that is why it is written only to the stick and never sent anywhere.
- When Luna gives up, `iso/build.sh` calls `luna --save-log` (item 41). With no stick nothing is written.

## Process owners and arguments

- The rule in `ARCH.md` ("Single owner per effect" and "Brake rule"): `Command::new` only in `moonlight`, `timed`,
  `vault` and `diag`. Every external command is in an allowlist in its owner, and the arguments are fixed by the
  code, not built from user text.
- Examples: `moonlight pair <host> --pin N` and `moonlight stream <host> <app>` (`ARCH.md`, "Language and
  contracts"); `moon-usb up <partition>` and `moon-usb down`; `kill -TERM` of its own child only.
- The D-Bus calls (NetworkManager, BlueZ, logind) are allowlisted in their owners (`ARCH.md`, "Single owner per
  effect"). Power off goes through logind `PowerOff` (`luna/src/adapters/power.rs`).
- The Luna loop calls the shell only for `luna --save-log`, the one declared exception (`ARCH.md`, "Single owner per
  effect").

## Flashing the stick (`scripts/flash.sh`)

- Refuses: a device that is not a whole disk node, NVMe disks, a disk that is neither removable nor on USB, a disk
  with a mounted partition, and an ISO that is not an ISO 9660 image with an MBR table. The device must exist in
  sysfs and must not be a partition.
- Confirmation: the user types the device name (for example `sdb`). After the prompt the checks run again, and the
  disk's identity (sysfs path, device number, model, serial and size) must be the same as before the prompt. A disk
  that took the same name while the prompt was open is refused.
- Read-back: after `dd`, the cache is flushed and the ISO region of the device must hash to the same SHA-256 as the
  ISO file. The partition table must still contain the ISO's entries, and the new partition must be FAT32 labelled
  `LUNADATA`.
- The script writes nothing to the ISO partitions beyond the `dd` copy, and it appends the vault partition with
  `sfdisk --no-reread --append`.
- Test mode (`FLASH_TARGET_FILE=1`) takes a regular file and needs no root. It is for the check script
  (`scripts/flash-check.sh`) only.
- "To define": whether `flash.sh` should refuse to run as a non-root user with a clear message, or whether the caller
  should run it through `pkexec` (harness rule for administrative commands). The code does not decide this.

## The session runs as root (phase 1)

- The build sets tty1 to autologin root and starts X and Luna from `/root/.bash_profile` (`iso/build.sh`). Luna
  needs root for the hardware it drives (NetworkManager, BlueZ, audio, display). The session has no other user.
- The decision is phase 1: the appearance first, with root. Phase 2 (item 21, blocked) wants a session without root,
  with a minimal user, no root login and no SSH, and a menu hidden from the boot. The current image does not do that.
- Access to the screen (Xorg) is limited by `-nolisten tcp` (`iso/build.sh`, `startx ... -nolisten tcp`), so X does
  not accept network clients. Ctrl+Alt+Fn does not leave Luna (`DontVTSwitch`, `xorg.conf.d`).
- The root password is not set by `iso/build.sh`. What the image holds for root, and whether `sshd` can be reached,
  is in "Known gaps".

## Software and licences

- Luna: Rust, with `rustls` 0.23 (features `ring`, `std`, `tls12`), `aes`, `cbc`, `pbkdf2`, `sha2`, `tar`, `zeroize`
  and `getrandom` (`luna/Cargo.toml`). `Cargo.lock` pins the versions.
- The ISO: Arch packages from `archlinux:latest` (`iso/docker-build.sh`) with `pacman -Syu` (`iso/build.sh`). Versions
  are not pinned by this repo: see "Known gaps".
- The Luna binary uses Slint under GPLv3 in this build (`README.md`, "License"). The ISO carries Moonlight and other
  packages under their own licences.
- iPXE binaries are pinned by SHA-256 in `scripts/ipxe.sha256` and checked by `scripts/prepare.sh`.

## PXE (experimental)

- A container (`server/`) runs proxy DHCP (dnsmasq, which answers PXE clients without changing the router's DHCP),
  TFTP for iPXE, and nginx for the kernel and the image. It runs on the host network with `NET_ADMIN`, `NET_RAW` and
  `NET_BIND_SERVICE` (`compose.yaml`).
- The HTTP server listens only on the IP of the interface (`server/entrypoint.sh`), not on all of them.
- PXE has no vault: the image runs from RAM and never asks for a password or saves (`README.md`).
- The PXE boot is not authenticated (see "Known gaps").

## Known gaps

These are facts from the code and the built ISO, with what is still open. Nothing here is fixed by this file.

**High priority: cloud-init is enabled in the image.** Its units (`cloud-config`, `cloud-final`, `cloud-init-local`,
`cloud-init-main`, `cloud-init-network`) come from releng and are enabled (checked in the build's airootfs, version
72b62a0). A datasource can deliver `user-data`, which cloud-init runs as root. A disk labelled `CIDATA` or a metadata
service at `169.254.169.254` are the usual sources. A device plugged into the laptop, or a cloud metadata answer on
the LAN, could therefore run code as root. Not closed by this repo: "to define" whether cloud-init is removed from
the image or its datasources are limited.

1. **Root without a password, autologin on tty1.** Whoever has the keyboard has root. Source: `iso/build.sh`,
   autologin and `.bash_profile`. Accepted for phase 1; phase 2 (item 21) is meant to close it.
2. **SSH is installed but not enabled.** The package list (`arch/pkglist.x86_64.txt` of the built ISO, 28/11)
   has `openssh 10.6p2-1`. Checked in the build's airootfs (version 72b62a0): no link in
   `multi-user.target.wants` or `sockets.target.wants`, and the presets (`90-systemd`, `99-default` with
   `disable *`) leave it off. `iso/build.sh` line 79 removes the `sshd.service` link. But `sshd_config` has
   `PermitRootLogin yes` and `PasswordAuthentication yes`. Anyone who starts sshd gets a root login with a password
   path. Root's password in the image is "to confirm": `/etc/shadow` is readable only by root, and the value was not
   read here.
3. **Services enabled in the image.** Checked in the build's airootfs: `bluetooth`, `NetworkManager`,
   `systemd-resolved`, the VM guest agents (`hv_*`, `vboxservice`, `vmtoolsd`, `vmware-vmblock-fuse`), and the
   cloud-init units (`cloud-config`, `cloud-final`, `cloud-init-local`, `cloud-init-main`, `cloud-init-network`),
   which come from releng. `avahi` is in the package list but not enabled. `nftables` and `iptables` are installed
   and no firewall rule is set by `iso/build.sh`, so every enabled listener is reachable from the LAN. Which of them
   listen is "to confirm".
4. **Unsigned PXE chain.** The iPXE binaries are pinned by hash, but `boot.ipxe`, the kernel and the initramfs are
   loaded over plain HTTP without a signature (`server/entrypoint.sh`). The proxy DHCP answers any PXE client on the
   LAN. A hostile device on the LAN could serve its own boot script and run code as root on a PXE laptop. PXE is
   experimental and has not been tested on real hardware (`README.md`).
5. **The build is not pinned.** `iso/docker-build.sh` uses `archlinux:latest` (no digest), runs `pacman -Syu` with no
   package snapshot (`iso/build.sh`), and the container runs with `--privileged`. A rebuild can pull other versions.
   The harness asks for exact version tags.
6. **`moon-usb up <partition>` takes any `/dev/` node.** The argument is checked only for `/dev/` and `..`
   (`iso/build.sh`). The only caller is Luna's vault owner, which passes the locator's partition, and the session
   is already root. Low risk, but it is a convention and not a code limit.
7. **Automatic pairing of input devices.** A device that advertises the gamepad class while no pad is connected is
   paired on its own, and a keyboard-capable device with that advertisement would type into the session
   (`ARCH.md`, "Known risks"). Closing it is listed there.
8. **Vault password loss.** A forgotten password means the saved configuration is lost. There is no recovery by
   design (`README.md`).

Also not protected: the password typed on the on-screen keyboard can leave copies in Slint's drawing strings
(`ARCH.md`, "Known debts"); and the support log's network block shows local IP addresses.

## Reporting a problem

- "To define": the reporting channel (email, issue tracker or private contact) and how to report a vulnerability
  without publishing it. The code and the repo do not set one.

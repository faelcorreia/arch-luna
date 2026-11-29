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
- **Not protected:** a weak password (PBKDF2 slows guessing, it does not stop a short one); the copies that Slint
  keeps for drawing while the password is shown with the show key (hidden, the password reaches Slint as bullets
  only; `ARCH.md`, "Known debts"); and the data at rest after the stick is copied elsewhere.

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
- Moonlight's own pairing log, read in moonlight-qt master `a85f933` (2026-11-29): the PIN is not printed. It is made
  in `app/cli/pair.cpp:61-62` and handed to the PIN screen by the `pairing` signal (`pair.cpp:88`), and neither
  `pair.cpp` nor `app/backend/nvpairingmanager.cpp` logs it. The salted PIN and the AES key derived from it
  (`nvpairingmanager.cpp:259-262`) are not logged either. The private key and the server certificate are not logged
  (`qCritical` texts at `nvpairingmanager.cpp:272-396` name the stage, not the bytes). What Moonlight does print:
  - `app/backend/nvhttp.cpp:551-553`: `qInfo() << "Executing request:" << url` at the verbose level, which is the
    default of `openConnectionToString` (`app/backend/nvhttp.h:142`). `pair` does not lower it (`app/main.cpp:822-825`
    only silences the `list` command). So the pairing URLs reach stderr with their queries: `clientcert=` (the hex of
    the client certificate, `nvpairingmanager.cpp:264-267`), `clientchallenge=` (`:298-299`),
    `serverchallengeresp=` (`:329-330`), `clientpairingsecret=` (`:376-377`).
  - `nvhttp.cpp:537-541` and `:559-561`: `qWarning` with the full URL of a timed-out request, so the same queries
    appear in a timeout (at the default level too, `:539`).
  - `app/main.cpp:132-133` redacts `&rikey=` and `&rikeyid=` (stream keys) from every log line; the pairing values
    have no such redaction.
  - On Linux Moonlight writes its log to stderr (`app/main.cpp:58-66`: `LOG_TO_FILE` is only for Windows and macOS
    release builds), and Luna sends stderr to `/tmp/moonlight.log` (`luna/src/adapters/moonlight.rs:244-245`).
  - Decided (pela sessão, por padrão): the support log and `diag.txt` filter those lines, see "Support logs without secrets".
    The pairing values are not the PIN and not a key, but they are the material an attacker would need to try PINs
    offline against a captured log, so they stay out of the stick.
- Pairing logs and the support log never carry the PIN, the password, a certificate or a pairing value
  (`ARCH.md`, "Config and state", `luna-logs/`).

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
- The file must not carry a password, a PIN, a certificate or a pairing value. The filter is `scrub` in
  `luna/src/adapters/diag/redact.rs` (tests in the same file), applied to each log tail by `net::log_tail`, so the
  support log and `diag.txt` ("Save diagnostics") both get it. It drops every line with `clientcert=`,
  `clientchallenge=`, `serverchallengeresp=` or `clientpairingsecret=` (the pairing requests Moonlight prints, see
  "Moonlight identity and PIN pairing"), every line with the word PIN in any case, and a PEM block from its
  `-----BEGIN` line to its `-----END` line. The rest of the text is kept byte for byte. Moonlight does not print the
  PIN, so the PIN rule is a guard, not a fix (read at moonlight-qt `a85f933`).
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
- The ISO: Arch packages from the Arch Linux Archive of the day in `iso/snapshot` (`iso/build.sh`), on the base image
  pinned by digest in the same file (`iso/docker-build.sh`). The ISO's mirrorlist is the default one. The container
  runs with `--privileged` (see "Known gaps").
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

**Closed by item 47: cloud-init, openssh and the VM guest agents are out of the image.** `iso/build.sh` removes
`cloud-init`, `openssh`, `hyperv`, `open-vm-tools`, `qemu-guest-agent` and `virtualbox-guest-utils-nox` from the package
list, and removes the units the archiso baseline enables for them (`cloud-init.target.wants`, the `hv_*`, `vboxservice`,
`vmtoolsd` and `vmware-vmblock-fuse` links) and the sshd drop-in with `PermitRootLogin yes`. Checked on the build of
item 47: the ISO's `arch/pkglist.x86_64.txt` has none of them, the airootfs has no `cloud-init*` link, and no `sshd`
binary exists. Before the change, a datasource (a disk labelled `CIDATA`, or the metadata service at `169.254.169.254`)
could deliver `user-data` that cloud-init runs as root. Guest integration with a hypervisor (clipboard, time sync, the
agents) is not in the image.

**Closed by item 58: inbound is closed by default.** `iso/build.sh` writes `/etc/nftables.conf` and enables
`nftables.service`. The input chain's policy is `drop`. It accepts loopback, established and related traffic, the
ICMP and ICMPv6 messages IP needs (echo, errors, neighbour discovery, router advertisement, MLD queries), DHCPv4 and
DHCPv6 replies, and mDNS (UDP 5353) only from private and link-local sources (IPv4 `10/8`, `172.16/12`, `192.168/16`,
`169.254/16`; IPv6 `fe80::/10`, `fc00::/7`). The output chain is open. Decided by the session, by default: no forward
chain (the laptop does not route), and mDNS is accepted from the private ranges, not from the exact subnet. In QEMU
(item 58's build, user-mode network with a host forward to guest port 5558) a listener in the guest gets no answer
while the ruleset is loaded, and accepts the connection after `nft flush ruleset`. Guest-initiated TCP and ping work
through the established state. The Moonlight stream was not tested with a host; it is in the checklist of the next
hardware round (item 4 of the backlog).

1. **Root without a password, autologin on tty1.** Whoever has the keyboard has root. Source: `iso/build.sh`,
   autologin and `.bash_profile`. Accepted for phase 1; phase 2 (item 21) is meant to close it. Checked on item 47's
   build in QEMU: the serial console (`serial-getty@ttyS0`) gave a root shell with no password prompt, so root's password
   is empty in the image; `iso/build.sh` does not set a password (the baseline's `/etc/shadow` is not read here).
2. **No remote login service.** `sshd` is not in the image (item 47). Nothing on the ISO accepts a remote shell; the
   only login paths are tty1 (autologin) and the serial console when the kernel line gives it one (see item 1).
3. **Services enabled in the image.** Checked on item 58's build (`*.wants`): `bluetooth`, `NetworkManager`,
   `systemd-resolved` and `nftables`. `avahi` has no enabled unit, but it stays in the image: `libcups` and
   `pipewire-pulse` require it (`pacman -Qi avahi`, "Required By"). Before item 48, `ss -ltnu` in the QEMU boot of
   item 47 (`captures/item47/`) showed resolved's LLMNR (TCP and UDP `5355`) and mDNS (UDP `5353`) on the LAN.
   **Item 48:** `iso/build.sh` sets resolved to `LLMNR=no` and `MulticastDNS=no`, so the `5355` sockets are gone
   (`captures/item48/`). The `luna` sockets are identified: the UDP `:5353` sockets (one per interface) and
   `127.0.0.1:<ephemeral>` are the `mdns-sd` crate's, used by Luna's own host discovery (`_nvstream._tcp`,
   `luna/src/adapters/moonlight.rs`); they stay, since the host list needs the browse. Luna registers no mDNS service
   of its own. **Item 58:** the firewall (see "Closed by item 58") drops inbound traffic to every listener except
   mDNS from private and link-local sources. Remaining LAN-facing listener: Luna's UDP `5353`, from local sources only.

4. **Unsigned PXE chain.** The iPXE binaries are pinned by hash, but `boot.ipxe`, the kernel and the initramfs are
   loaded over plain HTTP without a signature (`server/entrypoint.sh`). The proxy DHCP answers any PXE client on the
   LAN. A hostile device on the LAN could serve its own boot script and run code as root on a PXE laptop. PXE is
   experimental and has not been tested on real hardware (`README.md`).
5. **The build is pinned, but the container runs with `--privileged`.** The base image is fixed by digest and the
   packages come from the Arch Linux Archive of one day (`iso/snapshot`, read by `iso/docker-build.sh` and
   `iso/build.sh`). Moving the date or the digest is a commit that changes `iso/snapshot`. `--privileged` stays:
   mkarchiso needs loop devices and mounts for the ISO, and the Docker defaults do not allow them. The cost: a
   process in the container with root there has the host's devices, so only build on a machine that trusts the
   docker group. Every package comes from the official repos (no AUR, no outside source); the Luna binary is built
   from `luna/` in the container.
6. **`moon-usb up <partition>` takes any `/dev/` node.** The argument is checked only for `/dev/` and `..`
   (`iso/build.sh`). The only caller is Luna's vault owner, which passes the locator's partition, and the session
   is already root. Low risk, but it is a convention and not a code limit.
7. **Closed (item 61): automatic pairing of input devices.** Luna no longer pairs a device by itself. A new device
   pairs only when the user picks it on the Bluetooth screen, and the agent refuses any other pairing; known controllers
   reconnect by their bonded ID, which needs the link key (`ARCH.md`, "Known risks").
8. **Vault password loss.** A forgotten password means the saved configuration is lost. There is no recovery by
   design (`README.md`).

Also not protected: a password shown with the on-screen keyboard's show key can leave copies in Slint's drawing
strings (`ARCH.md`, "Known debts"); and the support log's network block shows local IP addresses.

## Reporting a problem

- Report a vulnerability privately through GitHub: the repository's **Security** tab, **Report a vulnerability**
  (GitHub's private vulnerability reporting). Only the maintainer sees the report until a fix is out.
- Do not open a public issue or pull request for a vulnerability, and do not post it elsewhere first.
- Include what is affected (ISO version from `/etc/luna/version` or the release, boot mode: stick, Ventoy or PXE),
  how to reproduce it, and what an attacker gains. A support log (`luna-logs/`) helps; check it before you attach it,
  since it shows local IP addresses.
- Bugs that are not security problems go to the public issue tracker.

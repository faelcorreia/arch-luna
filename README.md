<p align="center">
  <img src="assets/arch-luna-logo-1200.png" alt="Arch Luna" width="560">
</p>

<h1 align="center">Arch Luna</h1>
<p align="center"><em>Streaming gaming Linux: boot, connect, play.</em></p>

> [!WARNING]
> **Everything here was created by AI.**
>
> Every script, every config, every line of this README, and even the logo, was written and
> designed by artificial intelligence, with a human steering the way. It was built with care and
> tested where it could be, but it has not been audited, and it may break, misbehave, or simply not
> fit your hardware.
>
> **Use it at your own risk.** You are free to boot it, study it, fork it, and make it yours, just
> do so knowing that no warranty comes along for the ride (see [LICENSE](LICENSE)).
> Back up what matters, keep a spare USB stick nearby, and enjoy the game. 🌙

---

## What Arch Luna is

Arch Luna (formerly `moonlight-arch-iso`) is a live Linux image for one job: streaming games with
[Moonlight](https://moonlight-stream.org). It boots straight into **Luna**, a controller-first
interface written in Rust with [Slint](https://slint.dev). Luna lists your hosts, pairs them, starts
the stream, and gets out of the way. It runs from a USB stick or over the network (PXE).

- **Live only.** It is not an installer and does not install anything on the PC's disks.
- **Client only.** Arch Luna receives the stream; the game runs on another PC, the *host*. For the
  host, [Sunshine](https://github.com/LizardByte/Sunshine) is recommended, since it is open and works
  with Moonlight.
- **Controller first.** Everything is operable with a gamepad. A keyboard works too.

## Luna at a glance

<p align="center">
  <img src="assets/luna-home.png" alt="Luna's home screen: the Arch Luna logo at the top, a connected Wi-Fi icon, and the paired host Gaming PC online with its app tiles (Desktop, Steam Big Picture, Doom, Retro Arch, The Moonlit Kingdom Saga and Media), beside offline hosts." width="960">
</p>

Luna's Home with Wi-Fi connected, a paired host online, and its apps ready to stream. The host,
the network, and the apps in this screenshot are made up.

## Download

Every push to `main` publishes a Release with the final ISO and its `.sha256`:
**[latest release](https://github.com/faelcorreia/arch-luna/releases/latest)**. Each release is tagged
`v<version>` (`v0.1.0`, `v0.2.0`, ...); download `arch-luna-<date>-x86_64.iso` and the matching
`arch-luna-<date>-x86_64.iso.sha256` from the **Assets** list.

From a terminal, with the [GitHub CLI](https://cli.github.com):

```
gh release download --repo faelcorreia/arch-luna --pattern 'arch-luna-*' --dir arch-luna
```

Check the download, in the folder with both files:

```
sha256sum -c arch-luna-*.iso.sha256
```

The `.sha256` holds the bare file name, so the check works wherever the two files end up together.
To build the ISO yourself instead, see [Building](#building).

## Two recommended ways to use it

Get the ISO from the [latest release](#download), or build it yourself with [Building](#building) (it then
lands in `out/` under the data folder, `$MOON_ISO_DATA/out`, default
`/mnt/Data/Apps/moonlight-iso/out`). Then pick one of these two ways to put it on a stick. Both boot the
same ISO and both keep the optional saved configuration. Both go straight to Luna with no boot menu: choose
the stick in the machine's boot menu and Luna starts.

**1. Ventoy: the vault on the Ventoy data partition**

Install [Ventoy](https://www.ventoy.net) on the stick, mount its data partition, then run:

```
scripts/ventoy.sh out/arch-luna-<date>-x86_64.iso /media/<you>/Ventoy
```

It copies the ISO to the stick as `/arch-luna.iso` and sets `/ventoy/ventoy.json` so Ventoy boots that file at once,
with no Ventoy menu (`VTOY_DEFAULT_IMAGE`, `VTOY_MENU_TIMEOUT=0`, `VTOY_SECONDARY_BOOT_MENU=0`; other keys already in
the file are kept). It refuses a folder that is not the Ventoy partition. Ventoy's data partition is then also where
Luna keeps the encrypted configuration (`moonlight/conf.tar.enc`).

With the menu gone, the other ISOs on the stick cannot be picked from Ventoy. To get the menu back, delete those three
keys from the `control` list of `ventoy/ventoy.json`. A plain copy of the ISO, without the script, also works, but
Ventoy then shows its own menu first.

**2. `scripts/flash.sh`: the vault on a LUNADATA partition**

```
sudo scripts/flash.sh out/arch-luna-<date>-x86_64.iso /dev/sdX
```

It writes the ISO with `dd`, then adds a 64 MiB FAT32 partition labelled `LUNADATA` right after the ISO
(the ISO partitions are not touched), and reads the ISO back from the stick to check its hash. Before
writing it refuses NVMe disks, disks that are neither removable nor on USB (external USB hard disks are accepted), and the
disk that holds `/` or any mounted partition. It then shows the disk's model, serial and size and asks you to type the device
name (`sdX`) to confirm; the typed name with that model and serial is the guard against the wrong disk. If the disk changes
while the prompt is open, nothing is written. The whole disk is erased, except the saved configuration: if the stick already
has a vault (`moonlight/conf.tar.enc`), the script asks whether to keep it (default yes) and copies it to the new `LUNADATA`
unchanged, still encrypted.
Check the device name, model and serial with `lsblk` first. The details are in [`scripts/README.md`](scripts/README.md).

**Plain `dd` boots, but saves nothing**

```
sudo dd if=<iso> of=/dev/sdX bs=4M conv=fsync status=progress
```

Luna boots, but the stick then holds only the read-only ISO and its EFI partition. There is nowhere to
keep the configuration, so Luna starts without a saved one. Use it only for a quick look.

## Saved configuration (persistence)

Persistence is **optional**. By default Luna is stateless: nothing is kept between boots, and Luna never
nags you about it.

**What is saved:** Wi-Fi networks (NetworkManager), Moonlight hosts and their pairings, Bluetooth pairings
(BlueZ), and Luna's own preferences (language, text size, audio output, display mode).

**Where:** only on the boot stick, in one encrypted file, `moonlight/conf.tar.enc`, on the Ventoy data
partition or on the LUNADATA partition (one of the two ways above). Luna finds that partition by its ID
on the same disk as the ISO. It never scans other disks. Plaintext never goes to the stick, and nothing is
ever written to the PC's disks. A previous version is kept as `conf.tar.enc.bak`, and each write goes
through `conf.tar.enc.tmp` first.

**Turning it on:** Settings > **Save settings** explains what is saved and which stick it goes to, then asks
for a password (typed twice when the file is new). Nothing is written until you confirm.

**The password:** the first screen after boot asks for it when a vault exists, with the on-screen keyboard
already open. You can:

- type the password to open the saved configuration;
- **continue without saved settings** (the file stays as it is, and the question comes back on the next boot);
- **delete saved settings** (asks for confirmation first; no password needed).

A wrong password only shows an error. Once the configuration is open, Luna **autosaves** a few seconds after
each relevant change, as long as the password is in memory for this session. Power off saves too, when the
password is in memory.

**Forgotten password means lost configuration.** There is no recovery.

**Open the file on a PC** (in an empty folder; the password is asked on the terminal):

```
openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -md sha256 -in conf.tar.enc | tar -t    # lists the files
openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -md sha256 -in conf.tar.enc | tar -x    # extracts them
```

The file is the standard `openssl enc` format (`Salted__` header, AES-256-CBC, PBKDF2-HMAC-SHA256 with 600 000
rounds). The tar holds four paths, relative to `/`: `etc/NetworkManager/system-connections`,
`root/.config/Moonlight Game Streaming Project` (with `Moonlight.conf`, where the pairings are),
`var/lib/bluetooth`, and `root/.config/luna` (the preferences). `-md sha256` is passed so that older
OpenSSL versions, which default to another digest, read it the same way.

**PXE has no vault.** The network image runs from RAM and has no stick to save to, so it never asks for a
password and never saves.

**Language:** Luna asks for the language at boot when none is saved (English is shown until you choose).
The first batch has eight languages: English, Português (Brasil), Español, Русский, Deutsch, Français,
Polski and Türkçe. The choice also sets Moonlight's own language. The translations were **generated by
AI** — corrections are welcome (open an issue or a pull request).

## Requirements

### Network

Official guidance (from the [Moonlight setup guide](https://github.com/moonlight-stream/moonlight-docs/wiki/Setup-Guide)):

- Host: "Ethernet/wired connections highly recommended" between the PC and the router.
- Client: "5 GHz WiFi 5 (802.11ac) or WiFi 6 (802.11ax) strongly recommended".
- Outside your house only: "5 Mbps or higher upload speed" on the host.

**Wired, or 5 GHz Wi-Fi with a strong signal, is recommended for the client.** Arch Luna does not
measure your link yet.

Bitrate: the official guide has no bitrate table. The numbers below are the defaults Moonlight itself
computes for each mode (`getDefaultBitrate` in
[moonlight-qt's `streamingpreferences.cpp`](https://github.com/moonlight-stream/moonlight-qt/blob/master/app/settings/streamingpreferences.cpp)).
Lower frame rates use less (30 fps is half of 60 fps):

| Resolution | 30 fps | 60 fps |
|---|---|---|
| 720p (1280×720) | 5 Mbps | 10 Mbps |
| 1080p (1920×1080) | 10 Mbps | 20 Mbps |
| 1440p (2560×1440) | 20 Mbps | 40 Mbps |
| 4K (3840×2160) | 40 Mbps | 80 Mbps |

The image sets no bitrate, so Moonlight uses the default above. **Settings > Bitrate** in Luna chooses **Auto**
(the default above, the start value), **20, 40, 80 or 150 Mbps**. Auto removes the key from `Moonlight.conf`; the other
values write `bitrate=<kbps>` there. The choice is saved with the other settings and applies to the next stream.
On Wi-Fi a lower value can be steadier than the default.

### Memory (RAM)

- **PXE:** the network image is copied to RAM, so the laptop needs **at least 4 GB** (the image is about
  1.3 GB, see [PXE](#pxe-moonlight-over-the-network)).
- **USB stick:** the system runs from the stick. Whether it is copied to RAM is not verified (see
  [Known limits](#known-limits)).
- **Per resolution:** Moonlight publishes no RAM figures, so there is no official number to check against.
  Our estimate, not yet measured on real hardware: **4 GB minimum, 8 GB recommended** for 1080p and 1440p,
  and **8 GB** for 4K (video decode buffers grow with resolution, and the image itself is about 1.9 GB for
  the `fast` build and about 1.4 GB for the final build). Integrated GPUs take their video memory from this RAM.

## Controls

Everything works with a gamepad. The keyboard works for navigation and text too.

| Action | Gamepad | Keyboard |
|---|---|---|
| Move focus | D-pad or left stick | Arrow keys |
| Accept / open | **A** | Enter |
| Back | **B** | Esc or Backspace |
| Previous / next tab | **LB** / **RB** | Shift+Tab / Tab |
| Type on the on-screen keyboard | Stick and A to press keys; **X** space, **Y** upper case | Physical keys |
| Confirm the on-screen keyboard (OK) | **Start** | Enter on OK |
| Open the stream menu (during a stream) | Hold **Select+Start** for 2 seconds | Not available |
| End the stream (Moonlight's own combo) | **Select+Start+LB+RB** | Not in Luna |

Guide (Mode) is ignored: it belongs to the host's Steam. Select on its own does nothing in Luna.

**Stream menu.** Holding Select+Start for 2 seconds opens Luna over the stream, with: Back to game,
Audio, Display, Bluetooth, End stream, Quit game (on the host), and Power off. The combo is read without
taking the controller from the game, so the Select+Start+LB+RB stream exit still works. The native
combo does not open the menu.

**Stream hint.** When a stream starts, a band across the top of the screen shows the quit keys for 5 seconds:
Ctrl+Alt+Shift+Q on the keyboard, Select+Start+LB+RB on the controller, and Select+Start held for the menu. It
takes no focus and no input: the game keeps the keyboard and the controller. Its length is `stream_hint_ms`
in `/etc/luna/config.toml` (5000 by default; 0 turns it off).

## Tested controllers

- **Xbox 360 controller, wired.**
- **8BitDo Ultimate** (2.4 GHz dongle and, on models that have it, Bluetooth).
- **Not supported yet:** the Xbox wireless dongle. It needs the `xone` driver, which is not in the image.

Other controllers may work through the Linux kernel (Xbox USB and Bluetooth, DualSense, DualShock 4,
Switch Pro), but only the two above are tested.

## Building

```
iso/docker-build.sh fast     # test build: lz4, reuses the package cache, about 3 minutes, larger ISO
iso/docker-build.sh          # final build: lzma, from scratch, about 7 minutes
```

Both run in an Arch Linux container (`--privileged`, which mkarchiso needs for loop devices and mounts), so the host only needs Docker. Data goes to
`$MOON_ISO_DATA` (default `/mnt/Data/Apps/moonlight-iso`): `out/` (the ISO), `work/` (cleaned on every
build), `pkgcache/` (shared by both modes), `cargo/` and `luna-target/`. The ISO is named
`arch-luna-<date>-x86_64.iso`. The build script itself is [`iso/build.sh`](iso/build.sh).

The build is pinned by [`iso/snapshot`](iso/snapshot): `image=` is the base image by digest and `date=` is the day of
the [Arch Linux Archive](https://archive.archlinux.org/repos/) the packages come from, so two builds of the same commit
get the same packages. The ISO itself keeps Arch's normal mirrors. To move the snapshot forward, check that the day
exists in the archive (`curl -sI https://archive.archlinux.org/repos/AAAA/MM/DD/core/os/x86_64/core.db`), take the
digest of a recent base image (`docker pull archlinux:base-AAAAMMDD.0.N`, then
`docker inspect --format '{{index .RepoDigests 0}}' archlinux:base-AAAAMMDD.0.N`), and change both lines in a commit
of their own.

### In GitHub Actions

Nobody has to build the ISO locally: [`.github/workflows/iso.yml`](.github/workflows/iso.yml) does the
same build on GitHub's runners, and **every push to `main` is a release**. A manual run (**Actions** →
**ISO** → **Run workflow**) is only a test build.

**Every merge to `main` must bump [`VERSION`](VERSION)** (semver, `MAJOR.MINOR.PATCH`, without the `v`).
The push run reads it first: if the tag `v<VERSION>` already exists, the run fails before the build with
`bump the version in VERSION (v0.1.0 already released)`. Otherwise the run builds the final ISO, creates
the annotated tag `v<VERSION>`, pushes it and publishes the GitHub Release for it, with the ISO and the
`.sha256` attached. The release title is `Arch Luna v<VERSION>` and the notes are generated by GitHub
from the commits since the previous release. The tag push does not start another run: this workflow
listens to pushes on `main` only.

On `main`, `python3 -m unittest tests/test_version.py -v` makes the same check against the tags already
in the clone (no network); a fresh clone only learns about a new tag with `git fetch --tags`, so the
workflow remains the real brake.

- **Manual run**: the ISO is a preview, kept as an artifact of the run for 3 days and not published.
  Open the finished run in the **Actions** tab and download the `arch-luna-iso` artifact, which holds
  the ISO and the `.sha256`. With the GitHub CLI, from a checkout of this repository:
  `gh run download --name arch-luna-iso` (it unpacks into an `arch-luna-iso/` folder).

How the run works: `ubuntu-latest` (x86_64) first deletes the toolchains the build never uses (dotnet,
Android, GHC, CodeQL, the hosted tool cache) and stops if less than 25 GB is free, since the container
image, the package cache, `work/` and the ISO all live on the same disk. Then
`iso/docker-build.sh` (final, lzma, no `fast`) runs with `MOON_ISO_DATA=$RUNNER_TEMP/data`, so `out/`,
`work/`, `pkgcache/`, `cargo/` and `luna-target/` are inside the runner's temp folder. A build takes
about 20 to 40 minutes, and the job has a 90 minute ceiling.

Two folders are cached between runs with `actions/cache`: `pkgcache/` (about 1.7 GB), keyed by
[`iso/snapshot`](iso/snapshot), and `cargo/` (about 0.8 GB, the registry and the git checkouts, not the
build target), keyed by `luna/Cargo.lock`. Together they are under the 10 GB cache limit of the
repository. `luna-target/` is not cached (several GB, and it changes with every commit), so Luna is
compiled on every run. Push runs are all on the `main` ref, so each one reuses the caches of the
previous merge; the first run after changing `iso/snapshot` or `luna/Cargo.lock` writes a new cache.

To work on **Luna alone**, without building the ISO:

```
luna/scripts/dev-container.sh 'cargo test && cargo build --release'
```

That runs the command in an Arch container with Xvfb and openbox, so the UI can be tested and screenshotted.
The other helper scripts are described in [`luna/scripts/README.md`](luna/scripts/README.md).

## PXE: Moonlight over the network

> [!CAUTION]
> **PXE is completely experimental**: it has not been tested on a real laptop yet. For normal use, use the USB drive.

The laptop boots over the LAN (cable), without a USB drive: it downloads the kernel and a minimal Arch image
(live, fullscreen, Luna and Moonlight only) from this PC and runs everything in RAM. There is no saved
configuration in PXE.

### Laptop requirements

- **Network cable** (RJ45 or a USB adapter the firmware recognizes). PXE does not run over Wi-Fi.
- **Secure Boot off** (iPXE is not signed).
- **RAM:** at least 4 GB (the image is copied to RAM).
- Choose "boot from network / PXE / IPv4" in the boot menu (F12, F10, Esc, ...).

### How it works

- **proxyDHCP** (dnsmasq): does not replace the router's DHCP; it only answers PXE with "boot from here".
- **TFTP** serves iPXE (`ipxe.efi` for UEFI, `undionly.kpxe` for BIOS).
- **iPXE → HTTP** (nginx) downloads the boot script, kernel, initramfs and `airootfs.erofs` (about 1.3 GB, copied to RAM).
- Everything runs in a single container ([`server/`](server/)) on the host network, which discovers the interface IP
  at startup. The PC's IP is DHCP: if it changes, `docker compose restart`.
- Default interface `enp8s0` (cable, network 192.168.100.x). Another one: `PXE_IFACE=<if> docker compose up -d`.
- HTTP listens only on that interface's IP, not on all of them.

### Starting it up

```
iso/docker-build.sh fast                 # builds the ISO
scripts/prepare.sh /path/to/iso          # extracts kernel, initramfs and image, and checks iPXE
docker compose up -d --build             # starts the container named pxe
docker logs -f pxe                       # shows the laptop asking to boot
```

The data (iPXE and the image) lives in `/mnt/Data/Apps/pxe/` (`PXE_DATA`), outside the container: `tftp/`
and `www/`. The iPXE binaries are pinned by hash in [`scripts/ipxe.sha256`](scripts/ipxe.sha256).

## The image

Built from the archiso `baseline` configuration by [`iso/build.sh`](iso/build.sh):

- **Session:** autologin on tty1 starts Luna directly (`luna`, restarted if it exits). Luna runs fullscreen on X11
  (`xorg-server`, `xorg-xinit`) with openbox. X11 and not Wayland, because the display mirroring depends on it.
  Luna's output is in `/tmp/luna.log` (see [Troubleshooting](#troubleshooting)).
- **Streaming:** `moonlight-qt`, with Luna as the interface. Moonlight starts at the defaults shipped in the
  image: 4K, 60 fps, HEVC, 150 Mbps, frame pacing on, `capturesyskeys=0` (the grab does not swallow system keys
  such as volume and brightness).
- **Video:** Intel, AMD and NVIDIA drivers (`nvidia-open`, Turing and newer only), VA-API (`libva-utils` to check
  decoding). With no hardware decoding, Moonlight falls back to the software decoder.
- **Audio:** PipeWire with WirePlumber and `sof-firmware` for the Intel DSP of recent laptops. Volume and mute keys go to the
  default output.
- **Network and Bluetooth:** NetworkManager and BlueZ, with Wi-Fi and Bluetooth firmware.
- **No installer, no SSH.**

**Display:** with two or more screens, the image mirrors at the largest common resolution (or with scaling, if
there is none). Luna's Display screen switches between mirror and extended.

**Boot Wi-Fi:** if there is no network after 10 seconds, Luna opens its Wi-Fi screen. It can be skipped with B.
Wi-Fi is also in Settings.

## Troubleshooting

- **Luna's log:** everything Luna prints goes to `/tmp/luna.log`. The file is cleared at reboot and truncated once it is
  past 1 MiB. Each start and exit is marked in it with the exit status.
- **Luna does not stay up:** if it exits 5 times in a row, each time within 10 seconds, the session stops Luna's
  restart loop. The screen then shows the last lines of `/tmp/luna.log` and says that the full log is there. To keep it,
  copy the file to a USB stick. Reboot to try again.

## Known limits

Some things work in the test setup but are only confirmed on real hardware:

- **Controllers:** the Select+Start 2-second menu with a real controller, rumble, hotplug (unplug and plug back), and two
  controllers together. Bluetooth pairing of a real controller, headset and keyboard (including PIN entry) is also
  only checked on hardware.
- **Display and audio:** mirror and extend, HDMI modes, and a Bluetooth headset as output were tested only with simulated
  outputs (a fake `xrandr` and a PipeWire server with no sound card). The real result depends on the laptop and the screen.
- **Network:** a manual IP on a real router, saved Wi-Fi passwords across reconnects, DNS, and IPv6 are checked only on real hardware.
- **Sticks:** Ventoy and LUNADATA on a real stick, and the boot from an image written with `flash.sh`, are not yet confirmed.
  Booting the written image in a virtual machine has not been done either.
- **Vault after open:** after opening the saved configuration, the audio output and display mode it restores apply on the
  next boot. Language, text and pairings apply at once.
- **PXE:** the second stage of the firmware PXE (port 4011) is only confirmed on a real laptop. PXE is experimental.
- **Hardware decoding:** whether a given GPU decodes HEVC is shown by `vainfo` on the real machine. Without it, Moonlight uses
  the software decoder.
- **NVIDIA:** `nvidia-open` only supports Turing cards (GTX 16 and RTX) and newer.
- **Bitrate:** Auto (Moonlight's default) is the start value. Luna does not pick a bitrate from the link; you choose it in Settings > Bitrate.
- **RAM:** not measured per resolution (see [Memory](#memory-ram)).

## Security

Security decisions, the threat model and known gaps are in [SECURITY.md](SECURITY.md).

## License

- **Arch Luna and Luna** (the code in this repository): MIT, see [LICENSE](LICENSE) and `luna/Cargo.toml`.
- **The Luna binary** uses [Slint](https://slint.dev), distributed under GPLv3 in this build.
- **The ISO** also ships Moonlight and other packages under their own licenses.
- **Trademarks:** "Arch Linux" and the Arch Linux logo are trademarks of the Arch Linux project, and this
  project is not affiliated with or endorsed by it. The rest, including what that means for the name and the
  logo, is in [NOTICE](NOTICE).

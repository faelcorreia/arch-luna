<p align="center">
  <img src="assets/arch-luna-logo-1200.png" alt="Arch Luna — Streaming Gaming Linux" width="560">
</p>

<h1 align="center">Arch Luna</h1>
<p align="center"><em>Streaming gaming Linux — boot, connect, play.</em></p>

> [!WARNING]
> **Everything here was created by AI.**
>
> Every script, every config, every line of this README — and even the logo — was written and
> designed by artificial intelligence, with a human steering the way. It was built with care and
> tested where it could be, but it has not been audited, and it may break, misbehave, or simply not
> fit your hardware.
>
> **Use it at your own risk.** You are free to boot it, study it, fork it, and make it yours — just
> do so knowing that no warranty comes along for the ride (see [LICENSE](LICENSE)).
> Back up what matters, keep a spare USB stick nearby, and enjoy the game. 🌙

---

**Arch Luna** (formerly `moonlight-arch-iso`) is a minimal Linux with Moonlight, meant to run dedicated on devices: it boots, opens
Moonlight fullscreen, with no password, with controller support (USB and Bluetooth), Wi-Fi through a menu, HDMI audio and
HDMI mirroring (default) or extended (F9). It runs live (no installer, no SSH), from a USB drive or over the network (PXE).

**It is only the client.** Arch Luna receives the stream; the game runs on another PC, the *host*. For the host,
[Sunshine](https://github.com/LizardByte/Sunshine) is recommended (open, compatible with Moonlight).

## USB drive

First build the ISO: `iso/docker-build.sh fast` (it lands in `$MOON_ISO_DATA/out`). Then choose one of two recommended ways
to put it on a stick. Both boot the same ISO; they differ in where the saved configuration (Wi-Fi, Bluetooth pairings,
Moonlight hosts, Luna settings) can be kept.

**1. Ventoy: the vault on the Ventoy data partition**

Install [Ventoy](https://www.ventoy.net) on the stick and copy the ISO to it. Ventoy's data partition is then also the
place where Luna keeps the encrypted configuration (`moonlight/conf.tar.enc`), and the stick can hold other ISOs too.

**2. `scripts/flash.sh`: the vault on a LUNADATA partition**

```
sudo scripts/flash.sh out/arch-luna-<date>-x86_64.iso /dev/sdX
```

It writes the ISO with `dd`, then adds a 64 MiB FAT32 partition labelled `LUNADATA` right after the ISO (the ISO partitions
are not touched), and reads the ISO back from the stick to check its hash. Before writing it refuses NVMe disks, disks that
are not removable USB sticks, and the disk that holds `/` or any mounted partition. It then asks you to type the device name
(`sdX`) to confirm. The whole stick is erased. Check the device name with `lsblk` first.

**Plain `dd` works, but saves nothing**

`sudo dd if=<iso> of=/dev/sdX bs=4M conv=fsync status=progress` boots Luna, but the stick then holds only the read-only ISO
and its EFI partition. There is nowhere to keep the configuration, so Luna starts without a saved one. Use it only for a quick look.

**Persistence is optional.** By default Luna is stateless: nothing is kept between boots. Saving the configuration needs a
vault on the boot stick (one of the two ways above), and it is encrypted with the password you choose. Nothing is ever written
to the PC's disks, and PXE has no persistence at all.

# PXE — Moonlight over the network

> [!CAUTION]
> **PXE is completely experimental**: it has not been tested on a real laptop yet. For normal use, use the USB drive.

The laptop boots over the LAN (cable), without a USB drive: the laptop downloads the kernel and a minimal Arch image
(live, fullscreen, only with Moonlight) from this PC and runs everything in RAM.

## How it works

- **proxyDHCP** (dnsmasq): does not replace the router's DHCP; it only answers PXE with "boot from here".
- **TFTP**: serves iPXE (`ipxe.efi` for UEFI, `undionly.kpxe` for BIOS).
- **iPXE → HTTP** (nginx): downloads `boot.ipxe`, kernel, initramfs and `airootfs.erofs` (~1.5 GB, goes to RAM).
- Everything in a single container (`server/`), on the host network, which discovers the interface IP at startup.
  The PC's IP is DHCP: if it changes, `docker compose restart`.
- Default interface `enp8s0` (cable, network 192.168.100.x). Another one: `PXE_IFACE=<if> docker compose up -d`.
- HTTP listens only on that interface's IP, not on all of them.

## Laptop requirements

- **Network cable** (RJ45 or a USB adapter the firmware recognizes). PXE does not run over Wi-Fi.
- **Secure Boot off** (iPXE is not signed).
- **RAM**: at least 4 GB (the ~1.5 GB image is copied to RAM).
- When booting, choose "boot from network / PXE / IPv4" in the boot menu (F12, F10, Esc…).

## Starting it up

```
iso/build.sh      # runs INSIDE an Arch container, see the header (builds the ISO)
scripts/prepare.sh /path/to/iso        # extracts kernel/initramfs/image and checks iPXE
docker compose up -d --build
docker logs -f pxe                                # shows the laptop asking to boot
```

The data (iPXE and the image) lives in `/mnt/Data/Apps/pxe/` (`PXE_DATA`), outside the instance:
`tftp/` and `www/`. The iPXE hash is pinned in `scripts/ipxe.sha256`.

## The image (`iso/build.sh`)

archiso `baseline` profile + `openbox` + `rofi` + `moonlight-qt`, NVIDIA (`nvidia-open`),
Radeon and Intel drivers, Wi-Fi and Bluetooth firmware, fonts (`ttf-dejavu`) and the network hooks
in the initramfs (`archiso_pxe_common`, `archiso_pxe_http`, `mkinitcpio-nfs-utils`).
No installer, no SSH. Autologin on tty1 → `moon-start` → `startx` → `moon-session`
(`xrandr` + `openbox` fullscreen, no frame → `moonlight`). Audio via PipeWire
(`sof-firmware` for the Intel DSP of recent laptops).
With no wired network, `moon-start` opens `nmtui` to pick a Wi-Fi network.

**Video (HDMI):** with two or more screens, `moon-display auto` mirrors at the largest common resolution
(or with scaling, if there is none); **F9** toggles between mirror and extended.
Drawing on X11 (and not Wayland/`cage`) is precisely because `cage` does not mirror.

**Media keys:** volume and mute (`XF86Audio*`) go to `wpctl` on the default output, capped at 150%;
brightness (`XF86MonBrightness*`) goes to `brightnessctl`. They work with Moonlight fullscreen.

**Menu (Meta+P, Menu key or Ctrl+Alt+M):** opens `moon-tui` (rofi, in a regular window): Audio (output, HDMI profile, volume), Screen/HDMI (mirror, extend, single output only), Wi-Fi (`nmtui`), Bluetooth (connect/pair), close and power off. It opens as a window, without depending on Moonlight's grab. If the keyboard is stuck by Moonlight, Ctrl+Alt+Shift+Z releases it.
**Saved configuration (encrypted):** Wi-Fi, Moonlight pairings and Bluetooth are kept in `moonlight/conf.tar.enc`
on the Ventoy partition (the one with the ISO), encrypted with AES-256 and PBKDF2 (600 thousand iterations). At boot, `moon-start`
asks for the password (3 attempts; empty Enter skips). On Power off and Close Moonlight it saves only if the boot password
is in memory; otherwise it skips silently. The menu's "Save configuration" option always asks for a password when
the boot one is not available: the current one (checked before writing) if a configuration already exists, or a new one (twice) the first time.
Each write goes through `.tmp` and keeps the previous version in `conf.tar.enc.bak`. Plaintext never goes to the USB drive.
Forgotten password = lost configuration (there is no recovery). It does not apply to PXE, which has no USB drive.
To open it on the PC (in an empty folder):

```
openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -in conf.tar.enc | tar t    # lists; use tar x to extract
```

Bluetooth > Pair: the search runs in the background (60s) and the list opens right away; "Atualizar lista" (Refresh list) rereads the devices. Only devices with a name appear; "Mostrar também sem nome" (Show unnamed too) sits at the bottom. Each `bluetoothctl` command has a time limit (pairing 30s, connection 15s); a failure shows the message and returns to the menu.

**Moonlight (defaults):** pt-BR, 4K 60 fps, HEVC, 150 Mbps, frame pacing on, `capturesyskeys=0` (the grab does not swallow system keys, such as volume and brightness) (`Moonlight.conf` in `iso/build.sh`).

**Building the ISO:** `iso/docker-build.sh` (final, lzma, from scratch, about 7 min) or `iso/docker-build.sh fast`
(test, lz4, reuses the package cache, about 3 min, larger ISO; `work/` is cleaned on every build, otherwise
mkarchiso skips steps from the previous run and does not produce an ISO). Runs in an Arch container
(`archlinux:latest`, `--privileged`), without depending on the host. Data in `/mnt/Data/Apps/moonlight-iso/`
(`out/`, `work/` — root-owned, delete it per container —, `pkgcache/` — the package cache, reused in both modes).
The ISO is named `arch-luna-<date>-x86_64.iso` (label `ARCHLUNA_<year><month>`). Logo in `assets/` (`arch-luna-logo.png` with transparent background; `-original.jpg` is the source).

## Known limits

- Mirror/extend and audio **were only tested with simulated outputs** (fake `xrandr`, audio server without a sound card).
  The real result depends on the laptop and the HDMI screen.

- The second stage of firmware PXE (port 4011) is only confirmed on the real laptop.
- Without hardware video acceleration, Moonlight falls back to the software decoder.
- `nvidia-open` only supports Turing cards (GTX 16 / RTX and newer).

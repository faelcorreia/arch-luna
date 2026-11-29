#!/bin/bash
# Runs INSIDE an Arch container, via docker-build.sh. FAST=1: lz4 (test); FAST=0: lzma (final). Both always clean /work first (otherwise mkarchiso skips steps using the stamps from the previous run); the package cache stays in pkgcache/, outside /work.
set -euo pipefail
# item 60: the packages come from the Arch Linux Archive of the day in iso/snapshot (docker-build.sh passes it). The
# container's mirrorlist points there, so pacman and pacstrap (the profile's pacman.conf includes it) get that day only.
# The default mirrorlist is saved first: the ISO gets it back (airootfs below), the archive is for the build only.
: "${MOON_SNAPSHOT_DATE:?build.sh: MOON_SNAPSHOT_DATE is not set (run it through docker-build.sh)}"
cp /etc/pacman.d/mirrorlist /tmp/mirrorlist.default
echo "Server = https://archive.archlinux.org/repos/${MOON_SNAPSHOT_DATE//-//}/\$repo/os/\$arch" > /etc/pacman.d/mirrorlist
rm -f /out/*.iso; rm -rf /work/* 2>/dev/null; pacman -Syyu --noconfirm archiso grub mtools dosfstools libisoburn squashfs-tools \
  rust pkgconf gcc fontconfig freetype2 libxkbcommon libxkbcommon-x11 libxcb libx11 libxcursor libxrandr libxi systemd
cp -r /usr/share/archiso/configs/baseline /profile
cd /profile
# item 49: pacstrap skips these files (the image never uses them): headers, static libs, pkg-config and cmake, docs,
# locales except pt_BR, pt and en, and NVIDIA parts with no use here (OptiX, DLSS/NGX, Vulkan SC, OpenCL, encode,
# FBC, optical flow, cudadebugger). pacman takes the last matching pattern, and '!' brings a path back.
# Kept: GL/EGL/Vulkan, cuda, nvcuvid, nvvm, tileiras, ptxjitcompiler, gpucomp, GSP firmware, qt6 and i18n data.
cat > /tmp/noextract.conf <<'NE'
NoExtract = usr/include/*
NoExtract = usr/lib/*.a
NoExtract = usr/lib/cmake/*
NoExtract = usr/lib/pkgconfig/*
NoExtract = usr/share/man/*
NoExtract = usr/share/doc/*
NoExtract = usr/share/info/*
NoExtract = usr/share/gtk-doc/*
NoExtract = usr/share/locale/*
NoExtract = !usr/share/locale/pt_BR/*
NoExtract = !usr/share/locale/pt/*
NoExtract = !usr/share/locale/en*
NoExtract = !usr/share/locale/locale.alias
NoExtract = usr/lib/libnvoptix*
NoExtract = usr/share/nvidia/nvoptix.bin
NoExtract = usr/lib/libnvidia-rtcore*
NoExtract = usr/lib/libnvidia-ngx*
NoExtract = usr/lib/nvidia/wine/*
NoExtract = usr/lib/libcudadebugger*
NoExtract = usr/lib/libnvidia-vksc*
NoExtract = usr/share/vulkansc/*
NoExtract = usr/lib/libnvidia-opencl*
NoExtract = usr/share/OpenCL/*
NoExtract = usr/lib/libnvidia-encode*
NoExtract = usr/lib/libnvidia-fbc*
NoExtract = usr/lib/libnvidia-opticalflow*
NE
sed -i '/^\[options\]/r /tmp/noextract.conf' pacman.conf
grep -q '^NoExtract = usr/include/\*$' pacman.conf || { echo "ERROR: NoExtract not added to /profile/pacman.conf ([options] missing?)" >&2; exit 1; }
cat >> packages.x86_64 <<PK
linux-firmware-intel
linux-firmware-realtek
linux-firmware-atheros
linux-firmware-mediatek
linux-firmware-broadcom
linux-firmware-amdgpu
networkmanager
mesa
libva-mesa-driver
intel-media-driver
libva-intel-driver
vulkan-intel
vulkan-radeon
moonlight-qt
qt6-wayland
alsa-utils
pipewire
pipewire-pulse
libpulse
wireplumber
bash
nano
xorg-server
xorg-xinit
xorg-xrandr
xorg-xset
xorg-setxkbmap
xf86-input-libinput
openbox
unclutter
sof-firmware
alsa-firmware
alsa-ucm-conf
ttf-dejavu
fontconfig
curl
openssl
mkinitcpio-nfs-utils
grub
bluez
bluez-utils
sdl2
usbutils
brightnessctl
inter-font
libxkbcommon-x11
libxcursor
libxi
libxrandr
nvidia-open
nvidia-utils
libva-nvidia-driver
libva-utils
pciutils
plymouth
nftables
PK
sort -u packages.x86_64 -o packages.x86_64
sed -i "/^arch-install-scripts$/d" packages.x86_64
# item 47: the baseline profile brings cloud-init (user-data runs as root), openssh (sshd_config allows root with a password)
# and the VM guest agents (hyperv, open-vm-tools, qemu-guest-agent, virtualbox-guest-utils-nox). None is in the image.
sed -i -E '/^(cloud-init|openssh|hyperv|open-vm-tools|qemu-guest-agent|virtualbox-guest-utils-nox)$/d' packages.x86_64
A=airootfs
mkdir -p $A/root $A/etc/systemd/system/getty@tty1.service.d $A/etc/systemd/system/multi-user.target.wants $A/usr/local/bin $A/etc/X11/xorg.conf.d
# item 60: the ISO's mirrorlist is the default one (the archive is for the build). Overlay wins over what pacstrap copied.
mkdir -p $A/etc/pacman.d && install -m 644 /tmp/mirrorlist.default $A/etc/pacman.d/mirrorlist
cat > $A/etc/X11/xorg.conf.d/10-luna-no-vt-switch.conf <<'XC'
Section "ServerFlags"
    Option "DontVTSwitch" "true"
EndSection
XC
cat > $A/etc/systemd/system/getty@tty1.service.d/autologin.conf <<AL
[Service]
ExecStart=
ExecStart=-/sbin/agetty --autologin root %I \$TERM
AL
rm -f $A/etc/systemd/system/multi-user.target.wants/sshd.service $A/etc/systemd/system/multi-user.target.wants/systemd-networkd.service $A/etc/systemd/system/sockets.target.wants/systemd-networkd.socket $A/etc/systemd/system/network-online.target.wants/systemd-networkd-wait-online.service
# item 47: the baseline also enables the units of the packages removed above (cloud-init, VM guest agents) and ships the
# sshd drop-in that allows root with a password. Removed here, so no link points at a missing unit and no cloud-init* is in *.wants.
rm -rf $A/etc/systemd/system/cloud-init.target.wants
rm -f $A/etc/systemd/system/multi-user.target.wants/hv_fcopy_daemon.service $A/etc/systemd/system/multi-user.target.wants/hv_kvp_daemon.service $A/etc/systemd/system/multi-user.target.wants/hv_vss_daemon.service $A/etc/systemd/system/multi-user.target.wants/vboxservice.service $A/etc/systemd/system/multi-user.target.wants/vmtoolsd.service $A/etc/systemd/system/multi-user.target.wants/vmware-vmblock-fuse.service
rm -f $A/etc/ssh/sshd_config.d/10-archiso.conf
ln -sf /usr/lib/systemd/system/NetworkManager.service $A/etc/systemd/system/multi-user.target.wants/NetworkManager.service
# item 48: resolved answers LLMNR (tcp/udp 5355) and mDNS (udp 5353) to the LAN, and nothing on the image needs them.
# Luna's host discovery has its own mDNS browse (mdns-sd, luna/src/adapters/moonlight.rs), not resolved's responder.
mkdir -p $A/etc/systemd/resolved.conf.d
printf '[Resolve]\nLLMNR=no\nMulticastDNS=no\n' > $A/etc/systemd/resolved.conf.d/luna.conf
# item 58: inbound closed by default. Loaded at boot by nftables.service (the unit comes with the nftables package).
# Outbound is open; the Moonlight stream comes back on established/related, since the client opens every flow first.
cat > $A/etc/nftables.conf <<'NFT'
#!/usr/bin/nft -f
# Arch Luna firewall (item 58). Inbound closed by default; outbound free. Decided by the session, by default:
# no forward chain (the laptop does not route); mDNS accepted from private and link-local ranges, not from the exact subnet.
flush ruleset

table inet filter {
    chain input {
        type filter hook input priority filter; policy drop;

        iif "lo" accept
        ct state invalid drop
        ct state established,related accept

        # ICMP needed for IP to work: echo, and the errors that path MTU and reachability depend on
        ip protocol icmp icmp type { echo-request, destination-unreachable, time-exceeded, parameter-problem } accept
        # ICMPv6: the same, plus neighbour discovery, router advertisement and MLD queries (multicast, mDNS over IPv6)
        ip6 nexthdr icmpv6 icmpv6 type {
            destination-unreachable, packet-too-big, time-exceeded, parameter-problem, echo-request,
            nd-router-solicit, nd-router-advert, nd-neighbor-solicit, nd-neighbor-advert, mld-listener-query
        } accept

        # DHCPv4 and DHCPv6 replies to this host's requests (the requests are outbound, so their replies are established)
        udp sport 67 udp dport 68 accept
        udp sport 547 udp dport 546 accept

        # mDNS (Luna host discovery, item 48): only from link-local and private ranges, not from the internet
        udp dport 5353 ip saddr { 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16 } accept
        udp dport 5353 ip6 saddr { fe80::/10, fc00::/7 } accept
    }

    chain output {
        type filter hook output priority filter; policy accept;
    }
}
NFT
mkdir -p $A/etc/systemd/system/multi-user.target.wants
ln -sf /usr/lib/systemd/system/nftables.service $A/etc/systemd/system/multi-user.target.wants/nftables.service
mkdir -p $A/etc/systemd/user/sockets.target.wants $A/etc/systemd/user/pipewire.service.wants
ln -sf /usr/lib/systemd/user/pipewire.socket $A/etc/systemd/user/sockets.target.wants/pipewire.socket
ln -sf /usr/lib/systemd/user/pipewire-pulse.socket $A/etc/systemd/user/sockets.target.wants/pipewire-pulse.socket
ln -sf /usr/lib/systemd/user/wireplumber.service $A/etc/systemd/user/pipewire.service.wants/wireplumber.service
ln -sf /usr/lib/systemd/system/bluetooth.service $A/etc/systemd/system/multi-user.target.wants/bluetooth.service
# the session runs as root and the audio services have ConditionUser=!root: lift it
for u in pipewire.service pipewire.socket pipewire-pulse.service pipewire-pulse.socket wireplumber.service; do
  mkdir -p $A/etc/systemd/user/$u.d
  printf '[Unit]\nConditionUser=\n' > $A/etc/systemd/user/$u.d/root.conf
done
echo "KEYMAP=br-abnt2" > $A/etc/vconsole.conf
cat > $A/usr/local/bin/moon-display <<'EOF'
#!/bin/bash
# moon-display [auto|mirror|extend|toggle]  - mirror or extend across the connected screens
state=/tmp/moon-display.mode
connected() { xrandr | awk '/ connected/{print $1}'; }
modes() { xrandr | awk -v o="$1" '$1==o{f=1;next} /^[^ ]/{f=0} f&&$1~/^[0-9]+x[0-9]+/{print $1}' | sort -u; }
mirror() {
  set -- $(connected)
  if [ $# -lt 2 ]; then xrandr --auto; return; fi
  base=$1; common=$(modes "$base")
  for o in "${@:2}"; do common=$(comm -12 <(echo "$common") <(modes "$o")); done
  m=$(echo "$common" | awk -Fx 'NF==2{print $1*$2, $0}' | sort -n | tail -1 | cut -d' ' -f2)
  if [ -z "$m" ]; then
    # no common resolution: mirror with scaling (the larger screen shows the smaller one's image stretched)
    best() { modes "$1" | awk -Fx 'NF==2{print $1*$2, $0}' | sort -n | tail -1 | cut -d' ' -f2; }
    bm=$(best "$base")
    args=(--output "$base" --mode "$bm" --pos 0x0 --primary)
    for o in "${@:2}"; do args+=(--output "$o" --mode "$(best "$o")" --same-as "$base" --scale-from "$bm"); done
    xrandr "${args[@]}"; return
  fi
  args=(--output "$base" --mode "$m" --pos 0x0 --primary)
  for o in "${@:2}"; do args+=(--output "$o" --mode "$m" --same-as "$base"); done
  xrandr "${args[@]}"
}
extend() {
  set -- $(connected)
  prev=$1; args=(--output "$1" --auto --primary)
  for o in "${@:2}"; do args+=(--output "$o" --auto --right-of "$prev"); prev=$o; done
  xrandr "${args[@]}"
}
case "${1:-auto}" in
  only) o=$2; args=(--output "$o" --auto --primary --pos 0x0)
        for x in $(connected); do [ "$x" != "$o" ] && args+=(--output "$x" --off); done
        xrandr "${args[@]}"; echo only > $state ;;
  mirror) mirror; echo mirror > $state ;;
  extend) extend; echo extend > $state ;;
  toggle) if [ "$(cat $state 2>/dev/null)" = extend ]; then "$0" mirror; else "$0" extend; fi ;;
  *) if [ "$(connected | wc -l)" -ge 2 ]; then mirror; echo mirror > $state; else xrandr --auto; fi ;;
esac
EOF
cat > $A/usr/local/bin/moon-session <<'EOF'
#!/bin/bash
# Every command before luna is bounded by timeout, or backgrounded when optional hardware may be missing,
# so a missing device or a stuck tool never keeps Luna from starting.
timeout 5 xset s off; timeout 5 xset -dpms; timeout 5 xset s noblank
timeout 5 setxkbmap -layout br -variant abnt2
# Moonlight (Qt) runs on the X11 platform (this line was in moon-start, the old path)
export QT_QPA_PLATFORM=xcb
# hybrid laptop: outputs wired to another GPU (e.g. HDMI on the NVIDIA) only show up after turning on the providers
for p in $(timeout 5 xrandr --listproviders | awk '/^Provider [1-9]/{sub(":","",$2);print $2}'); do timeout 5 xrandr --setprovideroutputsource $p 0 2>/dev/null; done
timeout -k 2 10 moon-display auto
openbox >/tmp/openbox.log 2>&1 &
# Luna is run with the controller: the mouse pointer stays hidden until the mouse moves, and hides again after 3 s
unclutter --start-hidden --timeout 3 --fork
sleep 1
# Luna's stdout and stderr go to /tmp/luna.log (cleared when it is past 1 MiB, and at reboot: /tmp is a tmpfs).
# A run that exits within 10 s is a fast restart. After 5 fast restarts in a row the loop stops (see the end).
LOG=/tmp/luna.log
fast=0
while :; do
  [ "$(stat -c %s "$LOG" 2>/dev/null || echo 0)" -gt 1048576 ] && : > "$LOG"
  began=$(date +%s)
  echo "$(date '+%F %T') start" >> "$LOG"
  luna >> "$LOG" 2>&1
  status=$?
  echo "$(date '+%F %T') exit $status" >> "$LOG"
  if [ $(( $(date +%s) - began )) -lt 10 ]; then fast=$((fast + 1)); else fast=0; fi
  [ "$fast" -ge 5 ] && break
  sleep 1
done
# Gives up: the support log goes to the boot stick's luna-logs/ (item 41: `luna --save-log` finds the stick like the
# vault does; with no stick it writes nothing). Then the message goes to a marker file and the session ends. xinit then
# closes X, and root's .bash_profile sees the marker and stays on tty1 in text mode (showing it) instead of starting X again.
luna --save-log "luna did not stay up: exited 5 times in a row, each within 10 seconds" >/dev/null 2>&1
printf '%s\n' "" "Luna did not stay up: it exited 5 times in a row, each time within 10 seconds." \
  "Last lines of $LOG:" "$(tail -n 25 "$LOG")" "" \
  "The full log is $LOG (cleared at reboot). A copy is in luna-logs/ on the boot stick when there is one." \
  "Type 'rm /tmp/luna-failed; exit' to try again, or reboot." > /tmp/luna-failed
exit 1
EOF
mkdir -p $A/root/.config/openbox
# Moonlight: defaults (keys from moonlight-qt/app/settings/streamingpreferences.cpp). videocfg 2=HEVC.
# No bitrate key: Moonlight computes it from the resolution and fps; Luna writes the Settings > Bitrate value (item 22).
# No language key either: Luna writes `language` from its own language at start and on each change (item 26).
mkdir -p "$A/root/.config/Moonlight Game Streaming Project"
cat > "$A/root/.config/Moonlight Game Streaming Project/Moonlight.conf" <<'EOF'
[General]
width=3840
height=2160
fps=60
videocfg=2
framepacing=true
vsync=true
capturesyskeys=0
defaultver=2
gamepadmouse=false
backgroundgamepad=false
EOF
cat > $A/root/.config/openbox/rc.xml <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<openbox_config xmlns="http://openbox.org/3.4/rc">
  <applications>
    <application class="*"><decor>no</decor><fullscreen>yes</fullscreen></application>
  </applications>
  <keyboard>
    <keybind key="F9"><action name="Execute"><command>moon-display toggle</command></action></keybind>
    <keybind key="XF86AudioRaiseVolume"><action name="Execute"><command>wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 10%+</command></action></keybind>
    <keybind key="XF86AudioLowerVolume"><action name="Execute"><command>wpctl set-volume @DEFAULT_AUDIO_SINK@ 10%-</command></action></keybind>
    <keybind key="XF86AudioMute"><action name="Execute"><command>wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle</command></action></keybind>
    <keybind key="XF86MonBrightnessUp"><action name="Execute"><command>brightnessctl set +10%</command></action></keybind>
    <keybind key="XF86MonBrightnessDown"><action name="Execute"><command>brightnessctl set 10%-</command></action></keybind>
  </keyboard>
</openbox_config>
EOF
cat > $A/usr/local/bin/moon-usb <<'EOF'
#!/bin/bash
# moon-usb up|down: mounts the Ventoy partition (the one with the ISO) at /mnt/usb; up prints the mount point.
# MOON_USB=<dir> skips the search (test).
case $1 in
  up)
    [ -n "${MOON_USB:-}" ] && { echo "$MOON_USB"; exit 0; }
    # A mount left by an earlier run (a timed-out mount that finished late) is taken off first, so /mnt/usb is ours.
    mountpoint -q /mnt/usb 2>/dev/null && umount /mnt/usb 2>/dev/null
    # moon-usb up <partition>: mounts that exact partition (Luna's vault, located by ID, never searched here).
    if [ -n "${2:-}" ]; then
      case $2 in /dev/*) ;; *) echo "moon-usb: partition must be a /dev node" >&2; exit 2 ;; esac
      case $2 in *..*) echo "moon-usb: bad partition" >&2; exit 2 ;; esac
      mkdir -p /mnt/usb; mount "$2" /mnt/usb 2>/dev/null && { echo /mnt/usb; exit 0; }; exit 1
    fi
    for d in $(blkid -t LABEL=Ventoy -o device); do
      mkdir -p /mnt/usb; mount "$d" /mnt/usb 2>/dev/null || continue
      if ls /mnt/usb/arch-luna*.iso /mnt/usb/archlinux-moonlight*.iso /mnt/usb/archlinux-baseline*.iso >/dev/null 2>&1; then echo /mnt/usb; exit 0; fi
      umount /mnt/usb
    done
    exit 1 ;;
  down) [ -n "${MOON_USB:-}" ] || umount /mnt/usb 2>/dev/null; sync ;;
  *) echo "uso: moon-usb up|down" >&2; exit 2 ;;
esac
EOF
chmod +x $A/usr/local/bin/moon-display $A/usr/local/bin/moon-session $A/usr/local/bin/moon-usb
cat > $A/root/.bash_profile <<'BP'
# tty1: Plymouth holds the screen (logo and copy bar) until here. --retain-splash keeps its last frame, so the TTY does
# not flash. After Luna crashed at start 5 times (moon-session writes /tmp/luna-failed), tty1 stays in text mode with the reason.
if [ "$(tty)" = "/dev/tty1" ]; then
  plymouth quit --retain-splash 2>/dev/null
  if [ -e /tmp/luna-failed ]; then clear; cat /tmp/luna-failed; else exec startx /usr/local/bin/moon-session -- vt1 -keeptty -nolisten tcp; fi
fi
BP
# silent boot: the kernel and systemd messages stay off the screen (the session starts on tty1). Only the boot
# entries that load the archiso kernel (grub, syslinux, systemd-boot) get the options; a line already having them is kept.
# splash: Plymouth's logo (item 34); removing it from the boot entries gives the plain archiso messages back.
for f in grub/*.cfg syslinux/*.cfg efiboot/loader/entries/*.conf; do
  [ -f "$f" ] || continue
  sed -i -E '/^[[:space:]]*(linux|linuxefi|APPEND|options)[[:space:]].*archisobasedir/{/loglevel=3/!s/$/ quiet splash loglevel=3/}' "$f"
done
# no boot menu (item 50): the stick boots Luna at once. UEFI (grub, also read by Ventoy's grub mode) gets timeout 0 and a
# hidden menu; BIOS (syslinux) loses its menu UI and asks nothing (PROMPT 0; TIMEOUT 0 would wait forever with a menu).
# The build fails if a file did not end up in that state, so a changed baseline cannot bring the menu back silently.
for f in grub/grub.cfg grub/loopback.cfg; do
  sed -i -E 's/^timeout=.*/timeout=0/; s/^timeout_style=.*/timeout_style=hidden/' "$f"
  grep -qx 'timeout=0' "$f" && grep -qx 'timeout_style=hidden' "$f" || { echo "build: $f still shows the boot menu" >&2; exit 1; }
done
sed -i -E '/^[[:space:]]*(UI|MENU|TIMEOUT|PROMPT)[[:space:]]/d; s/^DEFAULT[[:space:]]+arch[[:space:]]*$/&\nPROMPT 0/' syslinux/syslinux.cfg
grep -qx 'DEFAULT arch' syslinux/syslinux.cfg && grep -qx 'PROMPT 0' syslinux/syslinux.cfg \
  && ! grep -qiE '^[[:space:]]*(UI|MENU|TIMEOUT)[[:space:]]' syslinux/syslinux.cfg \
  || { echo "build: syslinux/syslinux.cfg still shows the boot menu" >&2; exit 1; }
sed -i "s|^file_permissions=(|file_permissions=(\n  [\"/usr/local/bin/luna\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-session\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-display\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-usb\"]=\"0:0:755\"|" profiledef.sh
[ "${FAST:-0}" = 1 ] && sed -i "s/^airootfs_image_tool_options=.*/airootfs_image_tool_options=('-zlz4')/" profiledef.sh
sed -i 's|^iso_name=.*|iso_name="arch-luna"|; s|^iso_label=.*|iso_label="ARCHLUNA_$(date --date="@${SOURCE_DATE_EPOCH:-$(date +%s)}" +%Y%m)"|; s|^iso_application=.*|iso_application="Arch Luna - streaming gaming Linux (Moonlight live)"|' profiledef.sh
grep -n '^iso_\|bootmodes\|file_permissions' profiledef.sh
sed -i 's/^root:x:0:0:root:\/root:.*/root:x:0:0:root:\/root:\/bin\/bash/' $A/etc/passwd 2>/dev/null || true
mkdir -p $A/etc/initcpio/install $A/etc/initcpio/hooks
cat > $A/etc/initcpio/install/archiso_wait_net <<HK
build() { add_runscript; }
help() { echo "Waits for udev to settle and the network card to appear before PXE networking."; }
HK
cat > $A/etc/initcpio/hooks/archiso_wait_net <<HK
run_hook() {
    udevadm settle --timeout=30
    n=0
    while [ \$n -lt 30 ]; do
        for d in /sys/class/net/*; do
            [ "\${d##*/}" != "lo" ] && [ -e "\$d" ] && break 2
        done
        n=\$((n+1)); sleep 1
    done
    udevadm settle --timeout=10
}
HK
# Item 57: when the archiso hook gives up (archisosearchuuid not found, no device, ...) it drops to the emergency shell
# through launch_interactive_shell. The Plymouth splash would hide that message, so the shell quits it first. The hook
# runs before mount_root, which is where the archiso mount handler (and so the shell) is called; the boot without a
# failure never reaches the shell, so the splash stays as it is.
cat > $A/etc/initcpio/install/archiso_plymouth_quit <<'HK'
build() { add_runscript; }
help() { echo "Quits Plymouth before the emergency shell, so the archiso failure message shows (item 57)."; }
HK
cat > $A/etc/initcpio/hooks/archiso_plymouth_quit <<'HK'
run_hook() {
    # archiso's ERROR lines go through msg(), which the boot entries' quiet silences: the failure would show as a bare
    # shell prompt. ERROR lines always print; everything else keeps msg()'s quiet rule.
    msg() {
        case "$1" in
            ERROR*) echo "$@" ;;
            *) [ "$(getarg quiet)" != "y" ] && echo "$@" ;;
        esac
    }
    # Same body as init_functions' launch_interactive_shell, with the splash quit first.
    launch_interactive_shell() {
        plymouth quit >/dev/null 2>&1 || true
        export PS1='[rootfs \W]\$ '
        {
            [ "$1" = "--exec" ] && exec sh -i
            sh -i
        } 0</dev/console 1>/dev/console 2>/dev/console
    }
}
HK
# Plymouth splash (item 34): the logo from luna/ui/theme.slint's colours, the bar while the copy to RAM runs.
# The archiso hook calls pv for that copy; the initramfs pv is a dd copy that tells Plymouth the percentage.
mkdir -p $A/etc/initcpio/luna $A/usr/share/plymouth/themes/luna $A/etc/plymouth $A/etc/systemd/system/plymouth-quit.service.d
cp /assets/plymouth/luna/* $A/usr/share/plymouth/themes/luna/
printf '[Daemon]\nTheme=luna\n' > $A/etc/plymouth/plymouthd.conf
cat > $A/etc/initcpio/luna/pv <<'PV'
#!/bin/sh
# pv SRC -o DST: archiso's copy to RAM (the initramfs has no real pv). Copies in 16 MiB blocks with dd and tells
# Plymouth the percentage (plymouth system-update), so the splash shows the bar. Without Plymouth the copy is the same.
src=$1
dst=$3
size=$(stat -c %s "$src") || exit 1
block=16777216
off=0
while [ "$off" -lt "$size" ]; do
    n=$((off / block))
    dd if="$src" of="$dst" bs=$block skip=$n seek=$n count=1 conv=notrunc 2>/dev/null || exit 1
    off=$((off + block))
    pct=$((off * 100 / size))
    [ "$pct" -gt 100 ] && pct=100
    plymouth system-update --progress=$pct >/dev/null 2>&1
done
exit 0
PV
chmod 755 $A/etc/initcpio/luna/pv
cat > $A/etc/initcpio/install/archiso_progress <<'HK'
build() {
    add_file /etc/initcpio/luna/pv /usr/bin/pv 755
    add_binary dd
    add_binary stat
}
help() { echo "pv for archiso's copy to RAM: a dd copy that feeds the Plymouth bar (item 34)."; }
HK
# Luna's splash stays up until its session starts on tty1 (the bash_profile quits it). Plymouth's own quit at
# multi-user is off, and getty does not wait for it any more (getty waits for plymouth-quit-wait by default).
printf '[Service]\nExecStart=\nExecStart=/usr/bin/true\n' > $A/etc/systemd/system/plymouth-quit.service.d/luna.conf
mkdir -p $A/etc/systemd/system/getty@tty1.service.d
printf '[Unit]\nAfter=\nAfter=systemd-user-sessions.service getty-pre.target\n' > $A/etc/systemd/system/getty@tty1.service.d/plymouth.conf
# plymouth-quit-wait holds until the quit above, which never comes: it only waits for nothing now (no start job).
mkdir -p $A/etc/systemd/system/plymouth-quit-wait.service.d
printf '[Service]\nExecStart=\nExecStart=/usr/bin/true\n' > $A/etc/systemd/system/plymouth-quit-wait.service.d/luna.conf
for f in $A/etc/mkinitcpio.conf.d/*.conf; do sed -i "s/^HOOKS=.*/HOOKS=(base udev plymouth modconf archiso archiso_plymouth_quit archiso_progress archiso_wait_net archiso_pxe_common archiso_pxe_http block filesystems)/" $f; done
# Plymouth's splash needs a DRM/framebuffer driver in the initramfs for the VM's -vga std (bochs) to draw the logo.
for f in $A/etc/mkinitcpio.conf.d/*.conf; do printf 'MODULES+=(bochs)\n' >> $f; done
grep -h HOOKS $A/etc/mkinitcpio.conf.d/*.conf
# Luna: built from /luna (read-only mount); target and cargo cache are outside /work, so an unchanged luna/ does not recompile
(cd /luna && cargo build --release --locked)
mkdir -p $A/usr/local/bin $A/etc/luna
# Arch Luna version for Settings > System: the build date, and the short commit when the build knows it (docker-build.sh).
echo "$(date +%Y-%m-%d)${MOON_GIT:+ $MOON_GIT}" > $A/etc/luna/version
install -m 755 /luna-target/release/luna $A/usr/local/bin/luna
install -m 644 /luna/config/config.toml $A/etc/luna/config.toml
mkarchiso -v -w /work -o /out /profile
ls /out/*.iso >/dev/null 2>&1 || { echo "ERROR: mkarchiso finished without producing an .iso in /out (see the log above)" >&2; exit 1; }
[ "${FAST:-0}" = 1 ] || rm -rf /work/*
ls -la /out

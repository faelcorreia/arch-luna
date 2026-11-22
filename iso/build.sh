#!/bin/bash
# Roda DENTRO de um container Arch, via docker-build.sh. FAST=1: lz4 e guarda a pasta de trabalho (teste); FAST=0: lzma do zero (final).
set -euo pipefail
rm -f /out/*.iso; [ "${FAST:-0}" = 1 ] || rm -rf /work/* 2>/dev/null; pacman -Syu --noconfirm archiso grub mtools dosfstools libisoburn squashfs-tools
cp -r /usr/share/archiso/configs/baseline /profile
cd /profile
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
sof-firmware
alsa-firmware
alsa-ucm-conf
ttf-dejavu
fontconfig
curl
mkinitcpio-nfs-utils
grub
bluez
bluez-utils
sdl2
usbutils
nvidia-open
nvidia-utils
libva-nvidia-driver
PK
sort -u packages.x86_64 -o packages.x86_64
sed -i "/^arch-install-scripts$/d" packages.x86_64
A=airootfs
mkdir -p $A/root $A/etc/systemd/system/getty@tty1.service.d $A/etc/systemd/system/multi-user.target.wants $A/usr/local/bin
cat > $A/etc/systemd/system/getty@tty1.service.d/autologin.conf <<AL
[Service]
ExecStart=
ExecStart=-/sbin/agetty --autologin root --noclear %I \$TERM
AL
rm -f $A/etc/systemd/system/multi-user.target.wants/sshd.service $A/etc/systemd/system/multi-user.target.wants/systemd-networkd.service $A/etc/systemd/system/sockets.target.wants/systemd-networkd.socket $A/etc/systemd/system/network-online.target.wants/systemd-networkd-wait-online.service
ln -sf /usr/lib/systemd/system/NetworkManager.service $A/etc/systemd/system/multi-user.target.wants/NetworkManager.service
mkdir -p $A/etc/systemd/user/sockets.target.wants $A/etc/systemd/user/pipewire.service.wants
ln -sf /usr/lib/systemd/user/pipewire.socket $A/etc/systemd/user/sockets.target.wants/pipewire.socket
ln -sf /usr/lib/systemd/user/pipewire-pulse.socket $A/etc/systemd/user/sockets.target.wants/pipewire-pulse.socket
ln -sf /usr/lib/systemd/user/wireplumber.service $A/etc/systemd/user/pipewire.service.wants/wireplumber.service
ln -sf /usr/lib/systemd/system/bluetooth.service $A/etc/systemd/system/multi-user.target.wants/bluetooth.service
echo "KEYMAP=br-abnt2" > $A/etc/vconsole.conf
cat > $A/usr/local/bin/moon-start <<MS
#!/bin/bash
for i in \$(seq 1 10); do nmcli -t -f STATE g | grep -q '^connected' && break; sleep 1; done
if ! nmcli -t -f STATE g | grep -q '^connected'; then clear; echo "Sem rede. Conecte no Wi-Fi (Activate a connection):"; sleep 2; nmtui; fi
for c in 0 1 2 3; do for s in Master Speaker Headphone PCM; do amixer -c \$c -q sset \$s 90% unmute 2>/dev/null; done; done
export QT_QPA_PLATFORM=xcb
startx /usr/local/bin/moon-session -- vt1 -keeptty -nolisten tcp
echo; echo "Moonlight fechou. Digite moon-start para abrir de novo, ou poweroff."
MS
chmod +x $A/usr/local/bin/moon-start
cat > $A/usr/local/bin/moon-display <<'EOF'
#!/bin/bash
# moon-display [auto|mirror|extend|toggle]  - espelho ou estendido entre as telas conectadas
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
    # sem resolucao em comum: espelha com escala (a tela maior mostra a imagem da menor esticada)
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
  mirror) mirror; echo mirror > $state ;;
  extend) extend; echo extend > $state ;;
  toggle) if [ "$(cat $state 2>/dev/null)" = extend ]; then "$0" mirror; else "$0" extend; fi ;;
  *) if [ "$(connected | wc -l)" -ge 2 ]; then mirror; echo mirror > $state; else xrandr --auto; fi ;;
esac
EOF
cat > $A/usr/local/bin/moon-session <<'EOF'
#!/bin/bash
xset s off; xset -dpms; xset s noblank
setxkbmap -layout br -variant abnt2
moon-display auto
openbox &
sleep 1
exec moonlight
EOF
mkdir -p $A/root/.config/openbox
cat > $A/root/.config/openbox/rc.xml <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<openbox_config xmlns="http://openbox.org/3.4/rc">
  <applications>
    <application class="*"><decor>no</decor><fullscreen>yes</fullscreen></application>
  </applications>
  <keyboard>
    <keybind key="F9"><action name="Execute"><command>moon-display toggle</command></action></keybind>
  </keyboard>
</openbox_config>
EOF
chmod +x $A/usr/local/bin/moon-display $A/usr/local/bin/moon-session
cat > $A/root/.bash_profile <<BP
[ "\$(tty)" = "/dev/tty1" ] && moon-start
BP
grep -q 'moon-start\|bash_profile' profiledef.sh || true
sed -i "s|^file_permissions=(|file_permissions=(\n  [\"/usr/local/bin/moon-start\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-session\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-display\"]=\"0:0:755\"|" profiledef.sh
[ "${FAST:-0}" = 1 ] && sed -i "s/^airootfs_image_tool_options=.*/airootfs_image_tool_options=('-zlz4')/" profiledef.sh
grep -n 'bootmodes\|file_permissions' profiledef.sh
sed -i 's/^root:x:0:0:root:\/root:.*/root:x:0:0:root:\/root:\/bin\/bash/' $A/etc/passwd 2>/dev/null || true
mkdir -p $A/etc/initcpio/install $A/etc/initcpio/hooks
cat > $A/etc/initcpio/install/archiso_wait_net <<HK
build() { add_runscript; }
help() { echo "Espera o udev assentar e a placa de rede aparecer antes da rede do PXE."; }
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
for f in $A/etc/mkinitcpio.conf.d/*.conf; do sed -i "s/^HOOKS=.*/HOOKS=(base udev modconf archiso archiso_wait_net archiso_pxe_common archiso_pxe_http block filesystems)/" $f; done
grep -h HOOKS $A/etc/mkinitcpio.conf.d/*.conf
mkarchiso -v -w /work -o /out /profile
[ "${FAST:-0}" = 1 ] || rm -rf /work/*
ls -la /out

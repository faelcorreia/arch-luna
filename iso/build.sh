#!/bin/bash
# Runs INSIDE an Arch container, via docker-build.sh. FAST=1: lz4 (test); FAST=0: lzma (final). Both always clean /work first (otherwise mkarchiso skips steps using the stamps from the previous run); the package cache stays in pkgcache/, outside /work.
set -euo pipefail
rm -f /out/*.iso; rm -rf /work/* 2>/dev/null; pacman -Syu --noconfirm archiso grub mtools dosfstools libisoburn squashfs-tools \
  rust pkgconf gcc fontconfig freetype2 libxkbcommon libxkbcommon-x11 libxcb libx11 libxcursor libxrandr libxi systemd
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
xterm
rofi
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
# the session runs as root and the audio services have ConditionUser=!root: lift it
for u in pipewire.service pipewire.socket pipewire-pulse.service pipewire-pulse.socket wireplumber.service; do
  mkdir -p $A/etc/systemd/user/$u.d
  printf '[Unit]\nConditionUser=\n' > $A/etc/systemd/user/$u.d/root.conf
done
echo "KEYMAP=br-abnt2" > $A/etc/vconsole.conf
cat > $A/usr/local/bin/moon-start <<MS
#!/bin/bash
# restores the encrypted config from the pendrive (once per boot); a failure never blocks Moonlight
R=\${MOON_ROOT:-/}; RUN=\${MOON_RUN:-/run}
if [ ! -e \$RUN/moon-cfg-done ]; then
  touch \$RUN/moon-cfg-done
  U=\$(timeout -k 2 15 moon-usb up 2>/dev/null) && [ -f \$U/moonlight/conf.tar.enc ] && {
    for i in 1 2 3; do
      printf 'Senha da configuracao (Enter pula): '; read -rs p; echo
      [ -n "\$p" ] || break
      if openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -in \$U/moonlight/conf.tar.enc -out \$RUN/moon-conf.tar -pass fd:3 3<<<"\$p" 2>/dev/null && tar -tf \$RUN/moon-conf.tar >/dev/null 2>&1; then
        tar -C \$R -xf \$RUN/moon-conf.tar; timeout 5 nmcli connection reload 2>/dev/null; timeout 15 systemctl restart bluetooth.service 2>/dev/null
        (umask 077; printf '%s' "\$p" > \$RUN/moon-pass)
        echo "Configuracao restaurada."; break
      fi
      echo "Senha errada."
    done
  }
  p=; rm -f \$RUN/moon-conf.tar; timeout -k 2 15 moon-usb down 2>/dev/null
fi
for i in \$(seq 1 10); do timeout 3 nmcli -t -f STATE g | grep -q '^connected' && break; sleep 1; done
if ! timeout 3 nmcli -t -f STATE g | grep -q '^connected'; then clear; echo "Sem rede. Conecte no Wi-Fi (Activate a connection):"; sleep 2; nmtui; fi
export QT_QPA_PLATFORM=xcb
startx /usr/local/bin/moon-session -- vt1 -keeptty -nolisten tcp
echo; echo "Moonlight fechou. Digite moon-start para abrir de novo, ou poweroff."
MS
chmod +x $A/usr/local/bin/moon-start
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
# hybrid laptop: outputs wired to another GPU (e.g. HDMI on the NVIDIA) only show up after turning on the providers
for p in $(timeout 5 xrandr --listproviders | awk '/^Provider [1-9]/{sub(":","",$2);print $2}'); do timeout 5 xrandr --setprovideroutputsource $p 0 2>/dev/null; done
# optional hardware: no Bluetooth adapter must not block the session, so it runs in the background
timeout 5 bluetoothctl power on >/dev/null 2>&1 &
timeout -k 2 10 moon-display auto
openbox >/tmp/openbox.log 2>&1 &
sleep 1
moon-audio &
while :; do luna; sleep 1; done
EOF
mkdir -p $A/root/.config/openbox
# Moonlight: defaults (keys from moonlight-qt/app/settings/streamingpreferences.cpp). videocfg 2=HEVC, language 19=pt-BR
mkdir -p "$A/root/.config/Moonlight Game Streaming Project"
cat > "$A/root/.config/Moonlight Game Streaming Project/Moonlight.conf" <<'EOF'
[General]
width=3840
height=2160
fps=60
bitrate=150000
videocfg=2
framepacing=true
vsync=true
capturesyskeys=0
language=19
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
    <keybind key="W-p"><action name="Execute"><command>moon-tui</command></action></keybind>
    <keybind key="Menu"><action name="Execute"><command>moon-tui</command></action></keybind>
    <keybind key="C-A-m"><action name="Execute"><command>moon-tui</command></action></keybind>
    <keybind key="F9"><action name="Execute"><command>moon-display toggle</command></action></keybind>
    <keybind key="XF86AudioRaiseVolume"><action name="Execute"><command>wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 10%+</command></action></keybind>
    <keybind key="XF86AudioLowerVolume"><action name="Execute"><command>wpctl set-volume @DEFAULT_AUDIO_SINK@ 10%-</command></action></keybind>
    <keybind key="XF86AudioMute"><action name="Execute"><command>wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle</command></action></keybind>
    <keybind key="XF86MonBrightnessUp"><action name="Execute"><command>brightnessctl set +10%</command></action></keybind>
    <keybind key="XF86MonBrightnessDown"><action name="Execute"><command>brightnessctl set 10%-</command></action></keybind>
  </keyboard>
</openbox_config>
EOF
cat > $A/usr/local/bin/moon-audio <<'EOF'
#!/bin/bash
# Keeps audio working on its own: turns on the HDMI profile, unmutes and sets 100% on each new output; HDMI becomes the default.
prev=""
while :; do
  pactl list cards 2>/dev/null | awk '/^\tName:/{c=$2} /^\tActive Profile: off/{o[c]=1}
    /^\t\toutput:hdmi[^ ]*:/{f=$1; sub(/:$/,"",f); if ($0 !~ /available: no/ && !(c in h)) h[c]=f}
    END{for(c in o) if (c in h) print c, h[c]}' | while read -r c p; do pactl set-card-profile "$c" "$p"; done
  cur=$(pactl list short sinks 2>/dev/null | awk '{print $2}')
  for n in $cur; do
    case " $prev " in *" $n "*) continue ;; esac
    pactl set-sink-mute "$n" 0; pactl set-sink-volume "$n" 100%
    case $n in *hdmi*|*HDMI*) pactl set-default-sink "$n" ;; esac
  done
  prev=$(echo $cur)
  sleep 3
done
EOF
cat > $A/usr/local/bin/moon-usb <<'EOF'
#!/bin/bash
# moon-usb up|down: mounts the Ventoy partition (the one with the ISO) at /mnt/usb; up prints the mount point.
# MOON_USB=<dir> skips the search (test).
case $1 in
  up)
    [ -n "${MOON_USB:-}" ] && { echo "$MOON_USB"; exit 0; }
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
cat > $A/usr/local/bin/moon-diag <<'EOF'
#!/bin/bash
# Collects diagnostics and saves them to the Ventoy pendrive (the one with the ISO), besides /tmp/diag.txt
f=/tmp/diag.txt
{
  echo "== wpctl"; wpctl status
  echo "== cards"; pactl list cards | grep -E 'Name:|Active Profile|available'
  echo "== sinks"; pactl list sinks short; pactl get-default-sink
  echo "== aplay"; aplay -l
  echo "== lsmod"; lsmod | grep -E 'snd_hda|nvidia|snd_sof'
  echo "== dmesg"; dmesg | grep -iE 'snd|hda|hdmi|audio|nvidia' | tail -40
  echo "== xrandr"; DISPLAY=:0 xrandr --listproviders; DISPLAY=:0 xrandr | grep -E 'connected|\*'
  echo "== moonlight.log"; tail -60 /tmp/moonlight.log
  echo "== openbox.log"; cat /tmp/openbox.log
} > $f 2>&1
if U=$(moon-usb up); then cp $f $U/diag.txt; moon-usb down; echo "Salvo no pendrive: diag.txt"; sleep 3; exit; fi
echo "Pendrive nao encontrado; arquivo em $f"; sleep 5
EOF
cat > $A/usr/local/bin/moon-save <<'EOF'
#!/bin/bash
# moon-save [auto]: writes the encrypted config to moonlight/conf.tar.enc on the pendrive (see README).
# Password in memory (/run/moon-pass, given at boot); without it: an existing conf asks for the current password, no conf asks for a new one twice.
# auto (Close/Power off): without a password in memory it skips silently, no rofi. MOON_ROOT/MOON_RUN/MOON_USB: paths (test).
umask 077
R=${MOON_ROOT:-/}; P=${MOON_RUN:-/run}/moon-pass
[ "${1:-}" = auto ] && [ ! -s "$P" ] && exit 0
U=$(moon-usb up) || { echo "Pendrive nao encontrado"; exit 1; }
trap 'moon-usb down' EXIT
d=$U/moonlight; c=$d/conf.tar.enc; t=$d/conf.tar.enc.tmp
if [ -s "$P" ]; then pw=$(cat "$P")
elif [ -f "$c" ]; then
  pw=$(rofi -dmenu -password -lines 0 -p "Senha atual" -normal-window </dev/null) || { echo "Cancelado"; exit 1; }
  ( set -o pipefail; openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -in "$c" -pass fd:3 3<<<"$pw" 2>/dev/null | tar -t >/dev/null ) \
    || { echo "Senha atual errada; nada gravado"; exit 1; }
else
  pw=$(rofi -dmenu -password -lines 0 -p "Nova senha" -normal-window </dev/null) || { echo "Cancelado"; exit 1; }
  p2=$(rofi -dmenu -password -lines 0 -p "Repita a senha" -normal-window </dev/null) || { echo "Cancelado"; exit 1; }
  [ -n "$pw" ] && [ "$pw" = "$p2" ] || { echo "Senhas diferentes ou vazias"; exit 1; }
fi
mkdir -p "$d"
tar -C "$R" -cf - etc/NetworkManager/system-connections "root/.config/Moonlight Game Streaming Project" var/lib/bluetooth 2>/dev/null \
  | openssl enc -aes-256-cbc -pbkdf2 -iter 600000 -salt -pass fd:3 -out "$t" 3<<<"$pw" || { rm -f "$t"; echo "Falhou ao cifrar"; exit 1; }
sync
[ -f "$c" ] && cp -f "$c" "$c.bak"
mv -f "$t" "$c" && sync
printf '%s' "$pw" > "$P"
echo "Configuracao salva no pendrive"
EOF
cat > $A/usr/local/bin/moon-tui <<'EOF'
#!/bin/bash
# Graphical menu (rofi) opened with Meta+P / Menu / Ctrl+Alt+M: audio, screen, Wi-Fi, Bluetooth.
# -normal-window: regular window (no keyboard/mouse grab), so it opens even with Moonlight focused.
exec 9>/tmp/moon-tui.lock; flock -n 9 || exit 0
S=@DEFAULT_AUDIO_SINK@
L=()
M() { local p=$1; shift; rofi -dmenu -i -normal-window -p "$p" "$@" -theme-str 'window{fullscreen:true;} listview{lines:12;} *{font:"DejaVu Sans 24";}'; }
msg() { rofi -e "$1" -normal-window -theme-str '*{font:"DejaVu Sans 24";}'; }
pick() { local p=$1; shift; printf '%s\n' "$@" | M "$p"; }
choose() { # L=("value<TAB>text"...); sets CHOSEN. Esc = back
  [ ${#L[@]} -eq 0 ] && { msg "Nada encontrado"; return 1; }
  local t=() l i; for l in "${L[@]}"; do t+=("${l#*$'\t'}"); done
  i=$(printf '%s\n' "${t[@]}" | M "$1" -format i) || return 1
  [ -n "$i" ] || return 1
  CHOSEN="${L[i]%%$'\t'*}"
}
audio() {
  while :; do
    o=$(printf '%s\n' "Saida de audio" "Perfil da placa (HDMI)" "Volume +10%" "Volume -10%" "Mudo liga/desliga" | M "Audio" -mesg "$(wpctl get-volume $S)  |  $(pactl get-default-sink)") || return
    case $o in
      "Saida de audio") mapfile -t L < <(pactl list sinks | awk -F': ' '/^\tName:/{n=$2} /^\tDescription:/{print n"\t"$2}')
         choose "Saida" && { pactl set-default-sink "$CHOSEN"; pactl set-sink-mute "$CHOSEN" 0; } ;;
      "Perfil da placa (HDMI)") mapfile -t L < <(pactl list cards | awk '/^\tName:/{c=$2} /^\tProfiles:/{p=1;next} /^\tActive Profile:/{p=0}
           p&&/^\t\t[a-z]/{f=$1; sub(/:$/,"",f); if ($0 !~ /available: no/ && f!="off") print c"|"f"\t"$0}')
         choose "Perfil" && pactl set-card-profile "${CHOSEN%%|*}" "${CHOSEN#*|}" ;;
      "Volume +10%") wpctl set-volume -l 1.5 $S 10%+ ;;
      "Volume -10%") wpctl set-volume $S 10%- ;;
      "Mudo liga/desliga") wpctl set-mute $S toggle ;;
    esac
  done
}
tela() {
  o=$(pick "Tela" "Espelhar" "Estender" "Reconhecer telas" "Somente uma saida") || return
  case $o in
    Espelhar) moon-display mirror ;; Estender) moon-display extend ;; "Reconhecer telas") moon-display auto ;;
    "Somente uma saida") mapfile -t L < <(xrandr | awk '/ connected/{print $1"\t"$1}'); choose "Saida" && moon-display only "$CHOSEN" ;;
  esac
}
btx() { # btx <sec> <cmd> <MAC>: bluetoothctl with a time limit; failure shows the output and returns to the menu
  local r c
  r=$(timeout "$1" bluetoothctl "$2" "$3" 2>&1); c=$?
  [ $c -eq 0 ] && return 0
  msg "Falhou: $2 (codigo $c)"$'\n'"$(printf '%s' "$r" | tail -3)"; return 1
}
novos() { # unpaired devices; $1=1 includes the unnamed ones (name = MAC with dashes)
  local pr m n
  pr=$(timeout 5 bluetoothctl devices Paired)
  timeout 5 bluetoothctl devices | while read -r _ m n; do
    echo "$pr" | grep -q "$m" && continue
    case $n in ''|"${m//:/-}") [ "$1" = 1 ] || continue ;; esac
    printf '%s\t%s %s\n' "$m" "$m" "$n"
  done
}
parear() { # background scan (60s), list opens right away; "Atualizar" rereads; only named devices, unless "Mostrar tambem sem nome"
  local sem=0 sp
  timeout 70 bluetoothctl --timeout 60 scan on >/dev/null 2>&1 9>&- & sp=$!
  while :; do
    mapfile -t L < <(novos $sem)
    L=("ATUALIZAR"$'\t'"Atualizar lista (procurando...)" "${L[@]}")
    [ $sem = 1 ] || L+=("MAIS"$'\t'"Mostrar tambem sem nome")
    choose "Parear" || break
    case $CHOSEN in
      ATUALIZAR) ;;
      MAIS) sem=1 ;;
      *) kill $sp 2>/dev/null # stop the scan before pairing
         btx 30 pair "$CHOSEN" && btx 15 trust "$CHOSEN" && btx 15 connect "$CHOSEN" && msg "Pareado e conectado"
         return ;;
    esac
  done
  kill $sp 2>/dev/null
}
bt() {
  timeout 5 bluetoothctl power on >/dev/null 2>&1
  o=$(pick "Bluetooth" "Conectar/desconectar pareado" "Parear novo (aparelho em modo de pareamento)") || return
  case $o in
    Conectar*) mapfile -t L < <(timeout 5 bluetoothctl devices Paired | while read -r _ m n; do
         timeout 5 bluetoothctl info "$m" | grep -q 'Connected: yes' && s="[x]" || s="[ ]"; printf '%s\t%s %s\n' "$m" "$s" "$n"; done)
       choose "Aparelho" && { if timeout 5 bluetoothctl info "$CHOSEN" | grep -q 'Connected: yes'; then btx 15 disconnect "$CHOSEN"; else btx 15 connect "$CHOSEN"; fi; } ;;
    Parear*) parear ;;
  esac
}
while :; do
  o=$(pick "Moonlight" "Audio" "Tela / HDMI" "Wi-Fi" "Bluetooth" "Salvar configuracao" "Diagnostico (salva no pendrive)" "Fechar Moonlight" "Desligar") || exit 0
  case $o in
    Audio) audio ;; "Tela / HDMI") tela ;; Wi-Fi) xterm -fa DejaVuSansMono -fs 16 -e nmtui ;; Bluetooth) bt ;;
    "Salvar configuracao") msg "$(moon-save 2>&1)" ;;
    Diag*) msg "$(moon-diag)" ;;
    "Fechar Moonlight") r=$(moon-save auto 2>&1) || msg "Config nao salva: $r"; pkill moonlight; exit 0 ;;
    Desligar) r=$(moon-save auto 2>&1) || msg "Config nao salva: $r"; systemctl poweroff ;;
  esac
done
EOF
chmod +x $A/usr/local/bin/moon-audio $A/usr/local/bin/moon-diag $A/usr/local/bin/moon-tui $A/usr/local/bin/moon-display $A/usr/local/bin/moon-session $A/usr/local/bin/moon-usb $A/usr/local/bin/moon-save
cat > $A/root/.bash_profile <<BP
[ "\$(tty)" = "/dev/tty1" ] && moon-start
BP
grep -q 'moon-start\|bash_profile' profiledef.sh || true
sed -i "s|^file_permissions=(|file_permissions=(\n  [\"/usr/local/bin/luna\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-start\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-session\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-display\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-tui\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-diag\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-audio\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-usb\"]=\"0:0:755\"\n  [\"/usr/local/bin/moon-save\"]=\"0:0:755\"|" profiledef.sh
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
for f in $A/etc/mkinitcpio.conf.d/*.conf; do sed -i "s/^HOOKS=.*/HOOKS=(base udev modconf archiso archiso_wait_net archiso_pxe_common archiso_pxe_http block filesystems)/" $f; done
grep -h HOOKS $A/etc/mkinitcpio.conf.d/*.conf
# Luna: built from /luna (read-only mount); target and cargo cache are outside /work, so an unchanged luna/ does not recompile
(cd /luna && cargo build --release --locked)
mkdir -p $A/usr/local/bin $A/etc/luna
install -m 755 /luna-target/release/luna $A/usr/local/bin/luna
install -m 644 /luna/config/config.toml $A/etc/luna/config.toml
mkarchiso -v -w /work -o /out /profile
ls /out/*.iso >/dev/null 2>&1 || { echo "ERROR: mkarchiso finished without producing an .iso in /out (see the log above)" >&2; exit 1; }
[ "${FAST:-0}" = 1 ] || rm -rf /work/*
ls -la /out

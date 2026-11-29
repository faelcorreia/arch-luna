#!/usr/bin/env bash
# Runs <cmd> in an archlinux:latest container with the repo mounted, Xvfb + openbox running on :99 (or on
# LUNA_DISPLAY_NUM, e.g. 98 when another agent uses :99) and the cargo cache in $MOON_ISO_DATA (default
# /mnt/Data/Apps/moonlight-iso). No build on the host. The Xvfb is inside the container: no host display is used.
#   luna/scripts/dev-container.sh 'cargo test && cargo build --release'
#   luna/scripts/dev-container.sh 'scripts/shot.sh pt_BR /shots/pt.png'
# It exports LUNA_DEV_CONTAINER=1 to the command: flow-check.sh refuses to run without it (item 64).
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: $0 '<command>'" >&2; exit 2; }
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
DATA="${MOON_ISO_DATA:-/mnt/Data/Apps/moonlight-iso}"
XNUM="${LUNA_DISPLAY_NUM:-99}"
mkdir -p "$DATA/cargo" "$DATA/luna-target" "$DATA/luna-shots"

exec docker run --rm --name "luna-dev-$XNUM" \
  -v "$REPO:/repo" -w /repo/luna \
  -v "$DATA/cargo:/cargo" -v "$DATA/luna-target:/luna-target" -v "$DATA/luna-shots:/shots" \
  -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/luna-target -e DISPLAY=:$XNUM -e XNUM="$XNUM" \
  -e LUNA_DEV_CONTAINER=1 \
  -e LUNA_CMD="$1" \
  archlinux:latest bash -c '
    set -euo pipefail
    pacman -Sy --noconfirm --needed rust gcc pkgconf fontconfig freetype2 libxkbcommon libxkbcommon-x11 \
      libxcb libx11 libxcursor libxrandr libxi mesa xorg-server-xvfb xorg-xwd xdotool xorg-xprop xorg-xrandr xterm openbox imagemagick gettext inter-font ttf-dejavu dbus expat pipewire pipewire-pulse wireplumber libpulse >/dev/null
    Xvfb :$XNUM -screen 0 1920x1080x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &
    for _ in $(seq 50); do [ -S /tmp/.X11-unix/X$XNUM ] && break; sleep 0.1; done
    openbox >/tmp/openbox.log 2>&1 &
    sleep 1
    bash -c "$LUNA_CMD"
  '

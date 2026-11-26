#!/usr/bin/env bash
# Roda <cmd> num contentor archlinux:latest com o repo montado, Xvfb + openbox ligados em :99 e o cache do
# cargo em $MOON_ISO_DATA (padrao /mnt/Data/Apps/moonlight-iso). Nada de build no host.
#   luna/scripts/dev-container.sh 'cargo test && cargo build --release'
#   luna/scripts/dev-container.sh 'scripts/shot.sh pt_BR /shots/pt.png'
set -euo pipefail
[ $# -ge 1 ] || { echo "uso: $0 '<comando>'" >&2; exit 2; }
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
DATA="${MOON_ISO_DATA:-/mnt/Data/Apps/moonlight-iso}"
mkdir -p "$DATA/cargo" "$DATA/luna-target" "$DATA/luna-shots"

exec docker run --rm --name luna-dev \
  -v "$REPO:/repo" -w /repo/luna \
  -v "$DATA/cargo:/cargo" -v "$DATA/luna-target:/luna-target" -v "$DATA/luna-shots:/shots" \
  -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/luna-target -e DISPLAY=:99 \
  -e LUNA_CMD="$1" \
  archlinux:latest bash -c '
    set -euo pipefail
    pacman -Sy --noconfirm --needed rust gcc pkgconf fontconfig freetype2 libxkbcommon libxkbcommon-x11 \
      libxcb libx11 libxcursor libxrandr libxi mesa xorg-server-xvfb xorg-xwd openbox imagemagick gettext inter-font ttf-dejavu >/dev/null
    Xvfb :99 -screen 0 1920x1080x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &
    for _ in $(seq 50); do [ -S /tmp/.X11-unix/X99 ] && break; sleep 0.1; done
    openbox >/tmp/openbox.log 2>&1 &
    sleep 1
    bash -c "$LUNA_CMD"
  '

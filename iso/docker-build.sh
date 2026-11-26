#!/bin/bash
# Builds the ISO in an Arch container, without touching the host.
#   docker-build.sh fast   test: lz4 compression, keeps the work folder (reuses packages)
#   docker-build.sh        final: lzma compression, from scratch
# Data in MOON_ISO_DATA (default /mnt/Data/Apps/moonlight-iso): out/ (ISO), work/ (mkarchiso, root-owned), pkgcache/,
# cargo/ (CARGO_HOME) and luna-target/ (CARGO_TARGET_DIR, the Luna build). luna/ is mounted read-only at /luna and
# assets/ at /assets: ui/app.slint loads ../../assets/ relative to /luna/ui.
set -euo pipefail
DATA="${MOON_ISO_DATA:-/mnt/Data/Apps/moonlight-iso}"
HERE="$(cd "$(dirname "$0")" && pwd)"
FAST=0; [ "${1:-}" = fast ] && FAST=1
mkdir -p "$DATA/out" "$DATA/work" "$DATA/pkgcache" "$DATA/cargo" "$DATA/luna-target"
exec docker run --rm --privileged -e FAST=$FAST --name moonlight-iso-build \
  -v "$HERE/build.sh:/build.sh:ro" -v "$HERE/../luna:/luna:ro" -v "$HERE/../assets:/assets:ro" \
  -v "$DATA/out:/out" -v "$DATA/work:/work" \
  -v "$DATA/pkgcache:/var/cache/pacman/pkg" \
  -v "$DATA/cargo:/cargo" -v "$DATA/luna-target:/luna-target" \
  -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/luna-target \
  archlinux:latest bash /build.sh

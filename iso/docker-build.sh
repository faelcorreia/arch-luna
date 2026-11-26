#!/bin/bash
# Builds the ISO in an Arch container, without touching the host.
#   docker-build.sh fast   test: lz4 compression, keeps the work folder (reuses packages)
#   docker-build.sh        final: lzma compression, from scratch
# Data in MOON_ISO_DATA (default /mnt/Data/Apps/moonlight-iso): out/ (ISO), work/ (mkarchiso, root-owned), pkgcache/.
set -euo pipefail
DATA="${MOON_ISO_DATA:-/mnt/Data/Apps/moonlight-iso}"
HERE="$(cd "$(dirname "$0")" && pwd)"
FAST=0; [ "${1:-}" = fast ] && FAST=1
mkdir -p "$DATA/out" "$DATA/work" "$DATA/pkgcache"
exec docker run --rm --privileged -e FAST=$FAST --name moonlight-iso-build \
  -v "$HERE/build.sh:/build.sh:ro" -v "$DATA/out:/out" -v "$DATA/work:/work" \
  -v "$DATA/pkgcache:/var/cache/pacman/pkg" archlinux:latest bash /build.sh

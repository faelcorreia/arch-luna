#!/bin/bash
# Gera a ISO num container Arch, sem mexer no host.
#   docker-build.sh fast   teste: compressao lz4 e guarda a pasta de trabalho (reaproveita pacotes)
#   docker-build.sh        final: compressao lzma, do zero
# Dados em MOON_ISO_DATA (padrao /mnt/Data/Apps/moonlight-iso): out/ (ISO), work/ (do mkarchiso, do root), pkgcache/.
set -euo pipefail
DATA="${MOON_ISO_DATA:-/mnt/Data/Apps/moonlight-iso}"
HERE="$(cd "$(dirname "$0")" && pwd)"
FAST=0; [ "${1:-}" = fast ] && FAST=1
mkdir -p "$DATA/out" "$DATA/work" "$DATA/pkgcache"
exec docker run --rm --privileged -e FAST=$FAST --name moonlight-iso-build \
  -v "$HERE/build.sh:/build.sh:ro" -v "$DATA/out:/out" -v "$DATA/work:/work" \
  -v "$DATA/pkgcache:/var/cache/pacman/pkg" archlinux:latest bash /build.sh

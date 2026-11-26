#!/bin/bash
# Prepares the PXE data: iPXE (TFTP) and kernel/initramfs/image (HTTP), from the ISO.
# Usage: scripts/prepare.sh /path/to/iso
set -euo pipefail
ISO="${1:?usage: prepare.sh <iso>}"
DATA="${PXE_DATA:-/mnt/Data/Apps/pxe}"
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$DATA/tftp" "$DATA/www"

# Official iPXE, with the hash pinned in ipxe.sha256
[ -f "$DATA/tftp/ipxe.efi" ]      || curl -fsSL -o "$DATA/tftp/ipxe.efi"      https://boot.ipxe.org/x86_64-efi/ipxe.efi
[ -f "$DATA/tftp/undionly.kpxe" ] || curl -fsSL -o "$DATA/tftp/undionly.kpxe" https://boot.ipxe.org/undionly.kpxe
(cd "$DATA/tftp" && sha256sum -c "$HERE/ipxe.sha256")

# takes from the ISO only what network boot uses (the ~1.5 GB image included)
chmod -R u+w "$DATA/www/arch" 2>/dev/null || true
rm -rf "$DATA/www/arch"
bsdtar -xf "$ISO" -C "$DATA/www" arch/boot/x86_64 arch/x86_64
echo "ready in $DATA:"; ls -lh "$DATA/www/arch/x86_64" "$DATA/www/arch/boot/x86_64"

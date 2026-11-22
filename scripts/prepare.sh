#!/bin/bash
# Prepara os dados do PXE: iPXE (TFTP) e kernel/initramfs/imagem (HTTP), a partir da ISO.
# Uso: scripts/prepare.sh /caminho/da/iso
set -euo pipefail
ISO="${1:?uso: prepare.sh <iso>}"
DATA="${PXE_DATA:-/mnt/Data/Apps/pxe}"
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$DATA/tftp" "$DATA/www"

# iPXE oficial, com o hash fixado em ipxe.sha256
[ -f "$DATA/tftp/ipxe.efi" ]      || curl -fsSL -o "$DATA/tftp/ipxe.efi"      https://boot.ipxe.org/x86_64-efi/ipxe.efi
[ -f "$DATA/tftp/undionly.kpxe" ] || curl -fsSL -o "$DATA/tftp/undionly.kpxe" https://boot.ipxe.org/undionly.kpxe
(cd "$DATA/tftp" && sha256sum -c "$HERE/ipxe.sha256")

# tira da ISO so o que o boot por rede usa (a imagem de ~1,5 GB inclusa)
chmod -R u+w "$DATA/www/arch" 2>/dev/null || true
rm -rf "$DATA/www/arch"
bsdtar -xf "$ISO" -C "$DATA/www" arch/boot/x86_64 arch/x86_64
echo "pronto em $DATA:"; ls -lh "$DATA/www/arch/x86_64" "$DATA/www/arch/boot/x86_64"

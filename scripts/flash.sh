#!/bin/bash
# Writes the Arch Luna ISO to a USB stick with dd, then appends a 64 MiB FAT32 partition labelled LUNADATA right
# after the ISO. The ISO partitions are not touched. The vault is found by that label (see
# luna/src/adapters/vault/locate.rs). After writing, the ISO region is read back from the device and its hash must
# match the ISO's.
#
# Usage: scripts/flash.sh <iso> <device>        (e.g. scripts/flash.sh out/arch-luna.iso /dev/sdb)
#
# Test mode: FLASH_TARGET_FILE=1 takes <device> as a regular file (never under /dev), runs every check except the
# removable, sysfs and mount checks, and needs no root. FLASH_SYSFS replaces /sys (tests only).
set -euo pipefail

DATA_MIB=64                 # size of the LUNADATA partition
SECTOR=512
ALIGN_SECTORS=2048          # partitions start on 1 MiB boundaries
DATA_SECTORS=$((DATA_MIB * 1024 * 1024 / SECTOR))
SYS="${FLASH_SYSFS:-/sys}"
FILE_MODE="${FLASH_TARGET_FILE:-0}"

die() { echo "flash.sh: $*" >&2; exit 1; }

for tool in dd sha256sum head stat sfdisk mkfs.fat blkid file mktemp; do
  command -v "$tool" >/dev/null 2>&1 || die "missing tool: $tool"
done

[ $# -eq 2 ] || { echo "usage: flash.sh <iso> <device>" >&2; exit 2; }
ISO="$1"
DEV="$2"
NAME="${DEV##*/}"

[ -f "$ISO" ] && [ -r "$ISO" ] || die "ISO not found or not readable: $ISO"
# ISO9660 signature "CD001" at byte 32769: refuses any file that is not an ISO.
[ "$(dd if="$ISO" bs=1 skip=32769 count=5 2>/dev/null)" = "CD001" ] || die "not an ISO 9660 image: $ISO"
ISO_BYTES=$(stat -c %s -- "$ISO")

# Refused in every mode, before anything else looks at the device.
case "$NAME" in
  nvme*) die "refusing $DEV: NVMe disks are never flashed by this script" ;;
esac

if [ "$FILE_MODE" = 1 ]; then
  case "$DEV" in
    /dev/*|/proc/*|/sys/*) die "refusing $DEV: with FLASH_TARGET_FILE=1 the target must be a regular file" ;;
  esac
  [ -f "$DEV" ] || die "not a regular file: $DEV"
  [ -w "$DEV" ] || die "not writable: $DEV"
else
  [ "$(dirname -- "$DEV")" = /dev ] || die "device must be a whole disk node such as /dev/sdb, got: $DEV"
  command -v lsblk >/dev/null 2>&1 || die "missing tool: lsblk"
  command -v blockdev >/dev/null 2>&1 || die "missing tool: blockdev"
  [ -d "$SYS/block/$NAME" ] || die "$DEV is not a disk known to sysfs"
  [ ! -e "$SYS/block/$NAME/partition" ] || die "$DEV is a partition: give the whole disk (e.g. /dev/sdb, not /dev/sdb1)"
  removable=$(cat "$SYS/block/$NAME/removable" 2>/dev/null || echo 0)
  transport=$(lsblk -dno TRAN "$DEV" 2>/dev/null | tr -d '[:space:]' || true)
  if [ "$removable" != 1 ] && [ "$transport" != usb ]; then
    die "refusing $DEV: not removable (removable=$removable, transport=${transport:-unknown}); only USB sticks are accepted"
  fi
  [ -b "$DEV" ] || die "not a block device: $DEV"
  # Refuses the disk that holds / (or any mounted partition, swap included): lsblk lists the disk and every child.
  mounted=$(lsblk -rnpo NAME,MOUNTPOINT "$DEV" 2>/dev/null | awk 'NF >= 2 && $2 != "" {print $1 " at " $2; exit}')
  [ -z "$mounted" ] || die "refusing $DEV: $mounted is mounted or in use; unmount it first"
fi

# The ISO must be an MBR (hybrid) image: the new partition goes into the MBR, next free slot.
ISO_TABLE=$(sfdisk -d "$ISO" 2>/dev/null) || die "cannot read the partition table of $ISO"
printf '%s\n' "$ISO_TABLE" | grep -q '^label: dos$' || die "$ISO has no MBR partition table (only hybrid MBR ISOs are supported)"
iso_partitions=$(printf '%s\n' "$ISO_TABLE" | grep ' : start=' | wc -l)
[ "$iso_partitions" -le 3 ] || die "$ISO already uses more than 3 MBR partitions"

# The LUNADATA partition starts at the first 1 MiB boundary after the ISO's last byte (or its last partition).
iso_end=$((ISO_BYTES / SECTOR))
while read -r start size; do
  [ $((start + size)) -gt "$iso_end" ] && iso_end=$((start + size))
done < <(printf '%s\n' "$ISO_TABLE" | sed -n 's/.*: *start= *\([0-9]*\), *size= *\([0-9]*\).*/\1 \2/p')
DATA_START=$(( (iso_end + ALIGN_SECTORS - 1) / ALIGN_SECTORS * ALIGN_SECTORS ))

if [ "$FILE_MODE" = 1 ]; then
  DEV_BYTES=$(stat -c %s -- "$DEV")
else
  DEV_BYTES=$(blockdev --getsize64 "$DEV")
fi
need_bytes=$(( (DATA_START + DATA_SECTORS) * SECTOR ))
[ "$DEV_BYTES" -ge "$need_bytes" ] || die "$DEV is too small: needs $((need_bytes / 1048576)) MiB, has $((DEV_BYTES / 1048576)) MiB"

echo "ISO:    $ISO ($((ISO_BYTES / 1048576)) MiB)"
echo "Target: $DEV ($((DEV_BYTES / 1048576)) MiB)"
echo "WARNING: everything on $DEV will be erased."
printf 'Type the device name (%s) to confirm: ' "$NAME" >&2
answer=""
read -r answer || true
[ "$answer" = "$NAME" ] || die "not confirmed, nothing was written"

echo "Writing the ISO with dd..."
dd if="$ISO" of="$DEV" bs=4M conv=fsync,notrunc status=progress
sync

# The ISO partitions must be unchanged by the append: each one must still be in the table after it.
echo "Appending LUNADATA partition at sector $DATA_START..."
printf 'start=%d, size=%d, type=c\n' "$DATA_START" "$DATA_SECTORS" | sfdisk --append "$DEV" >/dev/null
sync
[ "$FILE_MODE" = 1 ] || blockdev --rereadpt "$DEV" 2>/dev/null || true

# sfdisk -d lines are "<device> : start= N, size= M, type=T"; normalized to "start=N,size=M,type=T" for comparing.
normalize() { sed -e 's/^[^ ]* : //' -e 's/ *= */=/g' -e 's/, */,/g' -e 's/ *$//'; }
dev_table=$(sfdisk -d "$DEV")
printf '%s\n' "$ISO_TABLE" | grep ' : start=' | normalize | while read -r line; do
  printf '%s\n' "$dev_table" | normalize | grep -qxF "$line" || die "partition table changed: missing '$line'"
done
printf '%s\n' "$dev_table" | normalize | grep -qxF "start=$DATA_START,size=$DATA_SECTORS,type=c" \
  || die "LUNADATA partition not found where it was appended"

# Formats the 64 MiB in a temporary file and copies it into the device at the partition's offset (no root, no loop).
TMP=$(mktemp -d "${TMPDIR:-/tmp}/flash.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
mkfs.fat -F 32 -S 512 -n LUNADATA -C "$TMP/luna.img" $((DATA_MIB * 1024)) >/dev/null
dd if="$TMP/luna.img" of="$DEV" bs=1M seek=$((DATA_START * SECTOR / 1048576)) conv=notrunc status=none
sync

# Read back: the ISO region hash must equal the ISO's, and the partition must be FAT32 labelled LUNADATA.
# The append writes the new entry into the MBR partition table (bytes 446-509 of sector 0, inside the ISO region),
# so that 64-byte table is left out of the hash; the table itself is checked above (ISO entries and LUNADATA).
region_hash() { { head -c 446 "$1"; dd if="$1" iflag=skip_bytes,count_bytes skip=510 count=$((ISO_BYTES - 510)) bs=4M status=none; } | sha256sum | cut -d' ' -f1; }
echo "Checking the ISO region on the device..."
iso_hash=$(region_hash "$ISO")
dev_hash=$(region_hash "$DEV")
[ "$iso_hash" = "$dev_hash" ] || die "hash mismatch: the device does not hold the ISO (iso $iso_hash, device $dev_hash)"
echo "ISO hash ok (MBR partition table excluded): $iso_hash"

dd if="$DEV" of="$TMP/part.img" bs=1M skip=$((DATA_START * SECTOR / 1048576)) count="$DATA_MIB" status=none
label=$(blkid -p -o value -s LABEL "$TMP/part.img" 2>/dev/null || true)
[ "$label" = LUNADATA ] || die "LUNADATA label not found on the new partition (got '${label:-none}')"
file -s "$TMP/part.img" | grep -q 'FAT (32 bit)' || die "the new partition is not FAT32"
echo "LUNADATA ok: FAT32, label LUNADATA, sector $DATA_START, $DATA_MIB MiB"
echo "Done. Boot the stick; Luna keeps the vault in LUNADATA."

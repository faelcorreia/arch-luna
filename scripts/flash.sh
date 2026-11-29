#!/bin/bash
# Writes the Arch Luna ISO to a USB stick with dd, then appends a 64 MiB FAT32 partition labelled LUNADATA right after the ISO.
# The ISO partitions are not touched. The vault is found by that label (see luna/src/adapters/vault/locate.rs). After
# writing, the ISO region is read back from the device and its hash must match the ISO's.
#
# Usage: scripts/flash.sh <iso> <device>        (e.g. scripts/flash.sh out/arch-luna.iso /dev/sdb)
#
# The device checks run before the confirmation prompt and again after it. The disk's identity (sysfs path, device
# number, model, serial, size) is recorded before the prompt and must be the same after it, so a different disk that
# took the same name while the prompt was open is refused.
#
# Saved configuration: when the target's LUNADATA partition holds moonlight/conf.tar.enc (and .bak), the script asks
# whether to keep it (default yes), before the confirmation. The files are copied with mtools at the partition's byte
# offset (never mounted, never decrypted), written into the new LUNADATA, and checked by sha256 before and after the
# write. A failure after the ISO is written keeps the copy and prints its path.
#
# Test mode: FLASH_TARGET_FILE=1 takes <device> as a regular file (never under /dev), needs no root, and skips the
# mount and transport checks. FLASH_SYSFS replaces /sys for the sysfs checks, and is honoured only in test mode; in test
# mode the sysfs checks run only when FLASH_SYSFS is set, against the file's name. FLASH_TEST_SWAP=1 (test mode only)
# replaces the target file after the prompt, to exercise the identity check.
set -euo pipefail

DATA_MIB=64                 # size of the LUNADATA partition
SECTOR=512
ALIGN_SECTORS=2048          # partitions start on 1 MiB boundaries
DATA_SECTORS=$((DATA_MIB * 1024 * 1024 / SECTOR))
FILE_MODE="${FLASH_TARGET_FILE:-0}"
if [ "$FILE_MODE" = 1 ]; then
  SYS="${FLASH_SYSFS:-}"    # empty: no sysfs checks in test mode
else
  SYS=/sys
  if [ -n "${FLASH_SYSFS:-}" ]; then
    echo "flash.sh: FLASH_SYSFS is ignored outside test mode (FLASH_TARGET_FILE=1)" >&2
  fi
fi

die() { echo "flash.sh: $*" >&2; exit 1; }

TMP=""                      # temp dir for the image and the read-backs (removed on exit)
VAULT_DIR=""                # 0700 temp dir with the copied vault files (removed on exit, kept after a failed write)
VAULT_OFF=""                # byte offset of the LUNADATA partition that holds the vault, when there is one
VAULT_KEEP=0                # 1 from the start of the ISO write on: a failure from then on keeps VAULT_DIR
cleanup() {
  local status=$?
  if [ -n "$TMP" ]; then rm -rf -- "$TMP"; fi
  if [ -n "$VAULT_DIR" ]; then
    if [ "$VAULT_KEEP" = 1 ] && [ "$status" -ne 0 ]; then
      echo "flash.sh: the write failed after the ISO was written; the saved configuration copy is kept at $VAULT_DIR" >&2
      echo "flash.sh: when the stick works again, copy moonlight/conf.tar.enc back into LUNADATA (checked by sha256), then delete it" >&2
    else
      rm -rf -- "$VAULT_DIR"
    fi
  fi
}
trap cleanup EXIT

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

# One field of lsblk for the target ("" when unknown).
disk_field() { lsblk -dno "$1" "$DEV" 2>/dev/null | sed -e 's/^ *//' -e 's/ *$//' || true; }

# Checks on the sysfs entry of the target ($SYS/block/$NAME).
check_sysfs() {
  [ -d "$SYS/block/$NAME" ] || die "$DEV is not a disk known to sysfs"
  [ ! -e "$SYS/block/$NAME/partition" ] || die "$DEV is a partition: give the whole disk (e.g. /dev/sdb, not /dev/sdb1)"
  local removable transport
  removable=$(cat "$SYS/block/$NAME/removable" 2>/dev/null || echo 0)
  transport=""
  [ "$FILE_MODE" = 1 ] || transport=$(lsblk -dno TRAN "$DEV" 2>/dev/null | tr -d '[:space:]' || true)
  if [ "$removable" != 1 ] && [ "$transport" != usb ]; then
    die "refusing $DEV: not removable and not on USB (removable=$removable, transport=${transport:-unknown}); only removable or USB disks are accepted"
  fi
}

# Every check on the target. Called before the prompt and again after it.
check_target() {
  if [ "$FILE_MODE" = 1 ]; then
    case "$DEV" in
      /dev/*|/proc/*|/sys/*) die "refusing $DEV: with FLASH_TARGET_FILE=1 the target must be a regular file" ;;
    esac
    [ -f "$DEV" ] || die "not a regular file: $DEV"
    [ -w "$DEV" ] || die "not writable: $DEV"
    if [ -n "$SYS" ]; then check_sysfs; fi
  else
    [ "$(dirname -- "$DEV")" = /dev ] || die "device must be a whole disk node such as /dev/sdb, got: $DEV"
    command -v lsblk >/dev/null 2>&1 || die "missing tool: lsblk"
    command -v blockdev >/dev/null 2>&1 || die "missing tool: blockdev"
    check_sysfs
    [ -b "$DEV" ] || die "not a block device: $DEV"
    # Refuses the disk that holds / (or any mounted partition, swap included): lsblk lists the disk and every child.
    mounted=$(lsblk -rnpo NAME,MOUNTPOINT "$DEV" 2>/dev/null | awk 'NF >= 2 && $2 != "" {print $1 " at " $2; exit}')
    [ -z "$mounted" ] || die "refusing $DEV: $mounted is mounted or in use; unmount it first"
  fi
}

# Identity of the target: the sysfs path, the device number and, for a disk, model, serial and size.
device_identity() {
  if [ "$FILE_MODE" = 1 ]; then
    stat -c 'file %d:%i' -- "$DEV"
  else
    printf 'disk %s %s %s|%s|%s\n' "$(readlink -f "$SYS/block/$NAME/device" 2>/dev/null || true)" \
      "$(stat -c %t:%T -- "$DEV")" "$(disk_field MODEL)" "$(disk_field SERIAL)" "$(disk_field SIZE)"
  fi
}

check_target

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

IDENT_BEFORE=$(device_identity)

echo "ISO:    $ISO ($((ISO_BYTES / 1048576)) MiB)"
echo "Target: $DEV ($((DEV_BYTES / 1048576)) MiB)"
if [ "$FILE_MODE" != 1 ]; then
  echo "Model:  $(disk_field MODEL)"
  echo "Serial: $(disk_field SERIAL)"
  echo "Size:   $(disk_field SIZE)"
fi
# Saved configuration (vault). A LUNADATA partition of the target with moonlight/conf.tar.enc is found by its label and its
# byte offset; mtools reads it in place. The tools are required only when a LUNADATA partition is there, and are checked
# here, before anything is written.
sha_of() { sha256sum "$1" | cut -d' ' -f1; }

find_vault() {
  local start off label type
  while read -r start; do
    off=$((start * SECTOR))
    label=$(blkid -p -O "$off" -o value -s LABEL -- "$DEV" 2>/dev/null || true)
    [ "$label" = LUNADATA ] || continue
    for tool in mdir mcopy mmd; do
      command -v "$tool" >/dev/null 2>&1 || die "missing tool: $tool (needed to check the saved configuration on $DEV; install mtools)"
    done
    type=$(blkid -p -O "$off" -o value -s TYPE -- "$DEV" 2>/dev/null || true)
    [ "$type" = vfat ] || die "LUNADATA on $DEV is not FAT: nothing was written"
    if mdir -i "$DEV@@$off" ::moonlight/conf.tar.enc >/dev/null 2>&1; then
      VAULT_OFF=$off
      return 0
    fi
  done < <(sfdisk -d "$DEV" 2>/dev/null | sed -n 's/.*: *start= *\([0-9]*\),.*/\1/p' || true)
  return 0
}

# Copies the vault files at $VAULT_OFF into a new 0700 temp dir ($VAULT_DIR). Nothing is written to the target.
copy_vault() {
  local name
  VAULT_DIR=$(mktemp -d "${TMPDIR:-/tmp}/flash-vault.XXXXXX")
  for name in conf.tar.enc conf.tar.enc.bak; do
    if mdir -i "$DEV@@$VAULT_OFF" "::moonlight/$name" >/dev/null 2>&1; then
      mcopy -m -i "$DEV@@$VAULT_OFF" "::moonlight/$name" "$VAULT_DIR/$name" \
        || die "cannot read moonlight/$name on $DEV: nothing was written"
    fi
  done
  [ -f "$VAULT_DIR/conf.tar.enc" ] || die "cannot read moonlight/conf.tar.enc on $DEV: nothing was written"
}

find_vault
if [ -n "$VAULT_OFF" ]; then
  copy_vault
  echo "Saved configuration: moonlight/conf.tar.enc on $DEV, $(stat -c %s "$VAULT_DIR/conf.tar.enc") bytes, dated $(date -r "$VAULT_DIR/conf.tar.enc" '+%Y-%m-%d %H:%M')"
  printf 'Keep the saved configuration (vault)? [Y/n] ' >&2
  keep=""
  read -r keep || true
  case "$keep" in
    ""|y|Y|yes|YES) echo "The saved configuration will be kept." ;;
    n|N|no|NO) rm -rf -- "$VAULT_DIR"; VAULT_DIR=""; echo "The saved configuration will be discarded." ;;
    *) die "answer y or n: nothing was written" ;;
  esac
fi

echo "WARNING: everything on $DEV will be erased."
printf 'Type the device name (%s) to confirm: ' "$NAME" >&2
answer=""
read -r answer || true
[ "$answer" = "$NAME" ] || die "not confirmed, nothing was written"

# Test hook (file mode only): replaces the target with a copy under a new inode, as a stick swapped during the prompt would.
if [ "$FILE_MODE" = 1 ] && [ "${FLASH_TEST_SWAP:-0}" = 1 ]; then
  cp -p --sparse=always -- "$DEV" "$DEV.swap" && mv -f -- "$DEV.swap" "$DEV"
fi

# Re-run every check after the prompt, then require the same identity as before it.
check_target
[ "$(device_identity)" = "$IDENT_BEFORE" ] || die "$DEV changed while the prompt was open (another disk now has this name?): nothing was written"

VAULT_KEEP=1
echo "Writing the ISO with dd..."
dd if="$ISO" of="$DEV" bs=4M conv=fsync,notrunc status=progress
sync

# The new ISO partitions show up when dd closes the device, and a desktop automounts them; sfdisk then refuses a disk in
# use. Waits for udev, then unmounts whatever got mounted from the device (a few tries, as automount can come late).
if [ "$FILE_MODE" != 1 ]; then
  for _ in 1 2 3 4 5; do
    command -v udevadm >/dev/null 2>&1 && udevadm settle --timeout=10 || sleep 2
    mounted=$(lsblk -rnpo NAME,MOUNTPOINT "$DEV" 2>/dev/null | awk 'NF >= 2 && $2 != "" {print $1}')
    [ -n "$mounted" ] || break
    for part in $mounted; do umount "$part" 2>/dev/null || true; done
  done
  mounted=$(lsblk -rnpo NAME,MOUNTPOINT "$DEV" 2>/dev/null | awk 'NF >= 2 && $2 != "" {print $1 " at " $2; exit}')
  [ -z "$mounted" ] || die "the ISO was written, but $mounted stays mounted; unmount it and run again to add LUNADATA"
fi

# The ISO partitions must be unchanged by the append: each one must still be in the table after it.
echo "Appending LUNADATA partition at sector $DATA_START..."
# A desktop can still automount an ISO partition after the check above. --no-reread lets sfdisk write the table anyway
# (the ISO partitions are not changed), and partx then adds only the new partition to the kernel.
printf 'start=%d, size=%d, type=c\n' "$DATA_START" "$DATA_SECTORS" | sfdisk --no-reread --append "$DEV" >/dev/null
sync
if [ "$FILE_MODE" != 1 ]; then
  partx -a "$DEV" 2>/dev/null || partx -u "$DEV" 2>/dev/null || blockdev --rereadpt "$DEV" 2>/dev/null || true
fi

# Read-back on a disk drops the device's cached blocks first, so the hash and the table are read from the stick itself.
flush_device() { [ "$FILE_MODE" = 1 ] || blockdev --flushbufs "$DEV" || die "cannot flush the cache of $DEV before the read-back"; }

# sfdisk -d lines are "<device> : start= N, size= M, type=T"; normalized to "start=N,size=M,type=T" for comparing.
normalize() { sed -e 's/^[^ ]* : //' -e 's/ *= */=/g' -e 's/, */,/g' -e 's/ *$//'; }
flush_device
dev_table=$(sfdisk -d "$DEV")
printf '%s\n' "$ISO_TABLE" | grep ' : start=' | normalize | while read -r line; do
  printf '%s\n' "$dev_table" | normalize | grep -qxF "$line" || die "partition table changed: missing '$line'"
done
printf '%s\n' "$dev_table" | normalize | grep -qxF "start=$DATA_START,size=$DATA_SECTORS,type=c" \
  || die "LUNADATA partition not found where it was appended"

# Formats the 64 MiB in a temporary file and copies it into the device at the partition's offset (no root, no loop).
TMP=$(mktemp -d "${TMPDIR:-/tmp}/flash.XXXXXX")
mkfs.fat -F 32 -S 512 -n LUNADATA -C "$TMP/luna.img" $((DATA_MIB * 1024)) >/dev/null
if [ -n "$VAULT_DIR" ]; then
  # The vault files go into the image first, and each one is read back from the image and must match its copy.
  mmd -i "$TMP/luna.img" ::moonlight
  mkdir "$TMP/check"
  for name in conf.tar.enc conf.tar.enc.bak; do
    [ -f "$VAULT_DIR/$name" ] || continue
    mcopy -i "$TMP/luna.img" "$VAULT_DIR/$name" "::moonlight/$name"
    mcopy -i "$TMP/luna.img" "::moonlight/$name" "$TMP/check/$name"
    [ "$(sha_of "$TMP/check/$name")" = "$(sha_of "$VAULT_DIR/$name")" ] || die "moonlight/$name in the new image does not match its copy: LUNADATA was not written"
  done
fi
dd if="$TMP/luna.img" of="$DEV" bs=1M seek=$((DATA_START * SECTOR / 1048576)) conv=notrunc status=none
sync

# Read back: the ISO region hash must equal the ISO's, and the partition must be FAT32 labelled LUNADATA.
# The append writes the new entry into the MBR partition table (bytes 446-509 of sector 0, inside the ISO region),
# so that 64-byte table is left out of the hash; the table itself is checked above (ISO entries and LUNADATA).
region_hash() { { head -c 446 "$1"; dd if="$1" iflag=skip_bytes,count_bytes skip=510 count=$((ISO_BYTES - 510)) bs=4M status=none; } | sha256sum | cut -d' ' -f1; }
echo "Checking the ISO region on the device..."
iso_hash=$(region_hash "$ISO")
flush_device
dev_hash=$(region_hash "$DEV")
[ "$iso_hash" = "$dev_hash" ] || die "hash mismatch: the device does not hold the ISO (iso $iso_hash, device $dev_hash)"
echo "ISO hash ok (MBR partition table excluded): $iso_hash"

flush_device
dd if="$DEV" of="$TMP/part.img" bs=1M skip=$((DATA_START * SECTOR / 1048576)) count="$DATA_MIB" status=none
label=$(blkid -p -o value -s LABEL "$TMP/part.img" 2>/dev/null || true)
[ "$label" = LUNADATA ] || die "LUNADATA label not found on the new partition (got '${label:-none}')"
file -s "$TMP/part.img" | grep -q 'FAT (32 bit)' || die "the new partition is not FAT32"
echo "LUNADATA ok: FAT32, label LUNADATA, sector $DATA_START, $DATA_MIB MiB"

if [ -n "$VAULT_DIR" ]; then
  # Read back from the device: each vault file must match its copy.
  flush_device
  mkdir "$TMP/devcheck"
  for name in conf.tar.enc conf.tar.enc.bak; do
    [ -f "$VAULT_DIR/$name" ] || continue
    mcopy -i "$DEV@@$((DATA_START * SECTOR))" "::moonlight/$name" "$TMP/devcheck/$name" \
      || die "cannot read moonlight/$name back from $DEV"
    [ "$(sha_of "$TMP/devcheck/$name")" = "$(sha_of "$VAULT_DIR/$name")" ] || die "moonlight/$name on $DEV does not match its copy"
  done
  echo "Saved configuration kept: moonlight/conf.tar.enc and its copy match (sha256 checked on the device)"
  rm -rf -- "$VAULT_DIR"
  VAULT_DIR=""
fi
echo "Done. Boot the stick; Luna keeps the vault in LUNADATA."

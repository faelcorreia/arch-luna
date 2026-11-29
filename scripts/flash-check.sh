#!/bin/bash
# Tests scripts/flash.sh on a regular file (no root, no loop device, no real block device).
# Writes a copy of the ISO and a sparse target under $FLASH_TEST_DIR (default: /mnt/Data/Apps/moonlight-iso/flash-test),
# runs flash.sh in file mode, checks the partition table, the LUNADATA filesystem and the ISO hash, and runs the
# refusal cases (they must fail with a clear message and leave the target untouched). The sysfs refusals use a fake
# sysfs (FLASH_SYSFS) with regular files named like disks; the identity check is exercised with FLASH_TEST_SWAP=1,
# which replaces the target after the prompt.
#
# Usage: scripts/flash-check.sh            (ISO: $FLASH_CHECK_ISO or the first out/*.iso of the build)
# Set FLASH_CHECK_KEEP=1 to keep the large files after the run.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
FLASH="$HERE/flash.sh"
TEST_DIR="${FLASH_TEST_DIR:-/mnt/Data/Apps/moonlight-iso/flash-test}"
ISO_SRC="${FLASH_CHECK_ISO:-$(ls /mnt/Data/Apps/moonlight-iso/out/*.iso 2>/dev/null | head -n 1)}"
SECTOR=512
DATA_SECTORS=131072          # 64 MiB
TIMEOUT=900                  # per flash.sh run

mkdir -p "$TEST_DIR"
ISO="$TEST_DIR/iso-under-test.iso"
TARGET="$TEST_DIR/target.img"
TINY="$TEST_DIR/tiny.img"
FAKE_SYS="$TEST_DIR/fake-sys"
FAKE_DISK="$TEST_DIR/flashtestfake0"      # regular file named like a non-removable disk (fake sysfs)
FAKE_PART="$TEST_DIR/flashtestfake1p1"    # regular file named like a partition (fake sysfs)

cleanup() {
  if [ "${FLASH_CHECK_KEEP:-0}" != 1 ]; then
    rm -f "$ISO" "$TARGET" "$TINY" "$TEST_DIR"/part.img "$TEST_DIR/last.out" "$TEST_DIR/flashtestfake0" \
      "$TEST_DIR/flashtestfake1p1" "$TARGET.swap" "$TEST_DIR/vault.src" "$TEST_DIR/vault.back" "$TEST_DIR/novault.img"
    rm -rf "$FAKE_SYS"
  fi
}
trap cleanup EXIT

pass=0
fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
bad()  { fail=$((fail + 1)); echo "  FAIL: $1"; }

# expect_ok <desc> <cmd...>: the command must succeed.
expect_ok() {
  local desc="$1"; shift
  if "$@" >"$TEST_DIR/last.out" 2>&1; then ok "$desc"; else bad "$desc"; sed 's/^/        /' "$TEST_DIR/last.out"; fi
}

# expect_refused <desc> <message fragment> <cmd...>: must exit non-zero with the fragment on its output.
expect_refused() {
  local desc="$1" fragment="$2"; shift 2
  local status=0
  timeout "$TIMEOUT" "$@" >"$TEST_DIR/last.out" 2>&1 || status=$?
  if [ "$status" -ne 0 ] && grep -qF -- "$fragment" "$TEST_DIR/last.out"; then
    ok "$desc (exit $status: $(tail -n 1 "$TEST_DIR/last.out"))"
  else
    bad "$desc (exit $status)"; sed 's/^/        /' "$TEST_DIR/last.out"
  fi
}

fingerprint() { { head -c 1048576 "$1"; tail -c 1048576 "$1"; stat -c '%s %Y' "$1"; } | sha256sum; }

for tool in sfdisk mkfs.fat blkid file sha256sum truncate; do
  command -v "$tool" >/dev/null 2>&1 || { echo "missing tool: $tool" >&2; exit 1; }
done
[ -f "$ISO_SRC" ] || { echo "no ISO found (set FLASH_CHECK_ISO)" >&2; exit 1; }

echo "Preparing $TEST_DIR (copy of the ISO, sparse target)..."
rm -f "$ISO" "$TARGET" "$TINY"
timeout "$TIMEOUT" cp "$ISO_SRC" "$ISO"
ISO_BYTES=$(stat -c %s "$ISO")
truncate -s $((ISO_BYTES + 128 * 1024 * 1024)) "$TARGET"
truncate -s $((ISO_BYTES / 4)) "$TINY"          # too small on purpose
ISO_NAME="$(basename "$ISO")"
TARGET_NAME="$(basename "$TARGET")"

echo "Refusal cases (must fail before writing):"
# Fake disks in a fake sysfs: a non-removable disk and a partition. In test mode FLASH_SYSFS makes the sysfs checks run
# against this tree, for a regular file with the same name.
mkdir -p "$FAKE_SYS/block/flashtestfake0" "$FAKE_SYS/block/flashtestfake1p1"
echo 0 > "$FAKE_SYS/block/flashtestfake0/removable"
touch "$FAKE_SYS/block/flashtestfake1p1/partition"
touch "$FAKE_DISK" "$FAKE_PART"

fp_before=$(fingerprint "$TARGET")
expect_refused "NVMe device" "NVMe" env FLASH_SYSFS="$FAKE_SYS" "$FLASH" "$ISO" /dev/nvme0n1
expect_refused "NVMe device (even in file mode)" "NVMe" env FLASH_TARGET_FILE=1 "$FLASH" "$ISO" /dev/nvme0n1
expect_refused "non-removable disk (fake sysfs, test mode)" "not removable" \
  env FLASH_TARGET_FILE=1 FLASH_SYSFS="$FAKE_SYS" "$FLASH" "$ISO" "$FAKE_DISK" <<<"flashtestfake0"
expect_refused "a partition, not the disk (fake sysfs, test mode)" "is a partition" \
  env FLASH_TARGET_FILE=1 FLASH_SYSFS="$FAKE_SYS" "$FLASH" "$ISO" "$FAKE_PART" <<<"flashtestfake1p1"
expect_refused "FLASH_SYSFS is ignored outside test mode (real sysfs is used)" "not a disk known to sysfs" \
  env FLASH_SYSFS="$FAKE_SYS" "$FLASH" "$ISO" /dev/flashtestfake0
expect_refused "file mode refuses /dev paths" "must be a regular file" env FLASH_TARGET_FILE=1 "$FLASH" "$ISO" /dev/sda
expect_refused "real mode needs a /dev node" "whole disk node" "$FLASH" "$ISO" "$TARGET"
expect_refused "target too small" "too small" env FLASH_TARGET_FILE=1 "$FLASH" "$ISO" "$TINY"
expect_refused "wrong confirmation" "not confirmed" env FLASH_TARGET_FILE=1 "$FLASH" "$ISO" "$TARGET" <<<"wrong"
expect_refused "no input at the prompt" "not confirmed" env FLASH_TARGET_FILE=1 "$FLASH" "$ISO" "$TARGET" </dev/null
expect_refused "not an ISO" "not an ISO 9660" env FLASH_TARGET_FILE=1 "$FLASH" "$TARGET" "$TARGET"
expect_refused "target replaced after the prompt (identity changed)" "changed while the prompt was open" \
  env FLASH_TARGET_FILE=1 FLASH_TEST_SWAP=1 "$FLASH" "$ISO" "$TARGET" <<<"$TARGET_NAME"
fp_after=$(fingerprint "$TARGET")
if [ "$fp_before" = "$fp_after" ]; then ok "target untouched by the refusals"; else bad "target changed by a refusal"; fi

echo "Positive run (file mode):"
expect_ok "flash.sh writes the ISO, appends LUNADATA and checks the hash" \
  bash -c 'printf "%s\n" "$2" | timeout "$3" env FLASH_TARGET_FILE=1 "$1" "$4" "$5"' _ "$FLASH" "$TARGET_NAME" "$TIMEOUT" "$ISO" "$TARGET"
cat "$TEST_DIR/last.out"

table=$(sfdisk -d "$TARGET")
iso_table=$(sfdisk -d "$ISO")
echo "  partition table:"; printf '%s\n' "$table" | grep ' : start=' | sed 's/^/    /'

normalize() { sed -e 's/^[^ ]* : //' -e 's/ *= */=/g' -e 's/, */,/g' -e 's/ *$//'; }
iso_lines=$(printf '%s\n' "$iso_table" | grep ' : start=' | normalize)
missing=0
while read -r line; do
  printf '%s\n' "$table" | normalize | grep -qxF "$line" || missing=$((missing + 1))
done <<<"$iso_lines"
if [ "$missing" -eq 0 ]; then ok "the ISO partitions are unchanged"; else bad "$missing ISO partition(s) changed"; fi

last=$(printf '%s\n' "$table" | sed -n 's/.*: *start= *\([0-9]*\), *size= *\([0-9]*\), *type=c.*/\1 \2/p' | sort -n | tail -n 1)
read -r data_start data_size <<<"$last"
if [ "${data_size:-0}" = "$DATA_SECTORS" ] && [ "$data_start" -ge $(( (ISO_BYTES + SECTOR - 1) / SECTOR )) ]; then
  ok "LUNADATA after the ISO: sector $data_start, $data_size sectors (64 MiB, type c)"
else
  bad "LUNADATA not after the ISO or wrong size (start=${data_start:-?} size=${data_size:-?})"
fi

timeout 60 dd if="$TARGET" of="$TEST_DIR/part.img" bs=$SECTOR skip="$data_start" count="$DATA_SECTORS" status=none
fs_info=$(file -s "$TEST_DIR/part.img")
echo "  file -s: $fs_info"
blk=$(blkid -p -o export "$TEST_DIR/part.img")
echo "$blk" | sed 's/^/    /'
if printf '%s' "$fs_info" | grep -q 'FAT (32 bit)' && printf '%s' "$fs_info" | grep -q "LUNADATA"; then
  ok "LUNADATA is FAT32 with label LUNADATA (file -s)"; else bad "LUNADATA filesystem (file -s)"; fi
if echo "$blk" | grep -qx 'LABEL=LUNADATA' && echo "$blk" | grep -qx 'TYPE=vfat'; then
  ok "blkid sees LABEL=LUNADATA TYPE=vfat"; else bad "blkid does not see LUNADATA"; fi

# Same region as flash.sh: the first ISO_BYTES bytes minus the 64-byte MBR partition table (bytes 446-509).
region_hash() { { head -c 446 "$1"; dd if="$1" iflag=skip_bytes,count_bytes skip=510 count=$((ISO_BYTES - 510)) bs=4M status=none; } | sha256sum | cut -d' ' -f1; }
iso_hash=$(region_hash "$ISO")
target_hash=$(region_hash "$TARGET")
if [ "$iso_hash" = "$target_hash" ]; then ok "ISO region hash equals the ISO's, MBR table aside ($iso_hash)"; else bad "ISO region hash differs"; fi
# The only bytes of the ISO region that changed are the MBR entry of LUNADATA (sector 0, bytes 446-509).
changed=$(cmp -l "$ISO" "$TARGET" 2>/dev/null | awk -v n="$ISO_BYTES" '$1 <= n {print $1 - 1}' | awk '$1 < 446 || $1 > 509' | wc -l || true)
if [ "$changed" -eq 0 ]; then ok "no byte of the ISO region changed outside the MBR partition table"; else bad "$changed byte(s) of the ISO region changed outside the MBR table"; fi

echo "Saved configuration (vault), needs mtools:"
if ! command -v mcopy >/dev/null 2>&1 || ! command -v mmd >/dev/null 2>&1 || ! command -v mdir >/dev/null 2>&1; then
  bad "mtools missing (mcopy, mmd, mdir): the vault cases cannot run"
else
  # Stands for moonlight/conf.tar.enc: flash.sh copies the bytes and never looks inside, so random bytes do.
  VAULT_SRC="$TEST_DIR/vault.src"
  VAULT_BACK="$TEST_DIR/vault.back"
  head -c 5000 /dev/urandom > "$VAULT_SRC"
  vault_sha=$(sha256sum "$VAULT_SRC" | cut -d' ' -f1)
  # LUNADATA is the partition of $TARGET at sector $data_start (set by the positive run above; flash.sh writes it there again).
  plant_vault() {
    mmd -i "$TARGET@@$((data_start * SECTOR))" ::moonlight 2>/dev/null || true
    mcopy -o -i "$TARGET@@$((data_start * SECTOR))" "$VAULT_SRC" ::moonlight/conf.tar.enc
  }

  # Case 1: the vault is kept (answers: Y, then the device name). The new LUNADATA holds the same bytes.
  plant_vault
  expect_ok "vault present, answer Y: flash.sh keeps it" \
    bash -c 'printf "%s\n%s\n" "$2" "$3" | timeout "$4" env FLASH_TARGET_FILE=1 "$1" "$5" "$6"' _ "$FLASH" "Y" "$TARGET_NAME" "$TIMEOUT" "$ISO" "$TARGET"
  if grep -qF "Keep the saved configuration (vault)? [Y/n]" "$TEST_DIR/last.out"; then ok "the vault question is asked"; else bad "the vault question is missing"; fi
  rm -f "$VAULT_BACK"
  if mcopy -i "$TARGET@@$((data_start * SECTOR))" ::moonlight/conf.tar.enc "$VAULT_BACK" 2>/dev/null \
     && [ "$(sha256sum "$VAULT_BACK" | cut -d' ' -f1)" = "$vault_sha" ]; then
    ok "the new LUNADATA holds moonlight/conf.tar.enc with the same sha256"
  else
    bad "the new LUNADATA does not hold the same moonlight/conf.tar.enc"
  fi

  # Case 2: the vault is discarded (answers: n, then the device name). The new LUNADATA has no vault.
  plant_vault
  expect_ok "vault present, answer n: flash.sh discards it" \
    bash -c 'printf "%s\n%s\n" "$2" "$3" | timeout "$4" env FLASH_TARGET_FILE=1 "$1" "$5" "$6"' _ "$FLASH" "n" "$TARGET_NAME" "$TIMEOUT" "$ISO" "$TARGET"
  if mdir -i "$TARGET@@$((data_start * SECTOR))" ::moonlight/conf.tar.enc >/dev/null 2>&1; then
    bad "the vault is still on the new LUNADATA after answer n"
  else
    ok "answer n: the new LUNADATA has no moonlight/conf.tar.enc"
  fi

  # Case 3: no LUNADATA on the target: no vault question, the flash runs as before.
  NOVAULT="$TEST_DIR/novault.img"
  truncate -s $((ISO_BYTES + 128 * 1024 * 1024)) "$NOVAULT"
  expect_ok "target without LUNADATA: flash.sh runs" \
    bash -c 'printf "%s\n" "$2" | timeout "$3" env FLASH_TARGET_FILE=1 "$1" "$4" "$5"' _ "$FLASH" "$(basename "$NOVAULT")" "$TIMEOUT" "$ISO" "$NOVAULT"
  if grep -qF "Keep the saved configuration" "$TEST_DIR/last.out"; then bad "a vault question was asked on a target without vault"; else ok "no vault question on a target without LUNADATA"; fi
  rm -f "$NOVAULT"
fi

echo
echo "Result: $pass passed, $fail failed"
[ "$fail" -eq 0 ]

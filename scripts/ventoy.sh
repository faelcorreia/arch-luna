#!/bin/bash
# Puts the ISO on a Ventoy stick so it boots straight to Luna (item 50). Copies it as /arch-luna.iso and sets
# /ventoy/ventoy.json: the default image, menu timeout 0 and no secondary boot menu. Other keys of an existing
# ventoy.json, and its other control entries and plugins, are kept. Only the copy needs write access, so no root.
# Usage: scripts/ventoy.sh <iso> <ventoy-mountpoint>
set -euo pipefail
ISO="${1:?usage: ventoy.sh <iso> <ventoy-mountpoint>}"
MP="${2:?usage: ventoy.sh <iso> <ventoy-mountpoint>}"
IMAGE="/arch-luna.iso"
JSON="$MP/ventoy/ventoy.json"
PART="$MP/arch-luna.iso.part"
TMP="$JSON.tmp"
trap 'rm -f "$PART" "$TMP"' EXIT

command -v jq >/dev/null || { echo "ventoy.sh: needs jq" >&2; exit 1; }
[ -f "$ISO" ] || { echo "ventoy.sh: no such ISO file: $ISO" >&2; exit 1; }
[ -d "$MP" ]  || { echo "ventoy.sh: not a directory: $MP" >&2; exit 1; }

# refuse anything that is not the Ventoy data partition: it needs a ventoy/ folder or the label Ventoy
label=""
src=$(findmnt -n -o SOURCE --mountpoint "$MP" 2>/dev/null || true)
[ -n "$src" ] && label=$(blkid -s LABEL -o value "$src" 2>/dev/null || true)
if [ ! -d "$MP/ventoy" ] && [ "$label" != "Ventoy" ]; then
  echo "ventoy.sh: $MP is not the Ventoy partition (no ventoy/ folder and no label Ventoy)" >&2
  exit 1
fi

# the ISO first, so the json never names an image that is not there yet
cp "$ISO" "$PART"
mv -f "$PART" "$MP/arch-luna.iso"

# keep every control entry except the three keys this script sets, then add them (values are strings)
mkdir -p "$MP/ventoy"
FILTER='
  .control = (
    [ (.control // [])[]
      | select(all(keys[]; . as $k | ["VTOY_DEFAULT_IMAGE","VTOY_MENU_TIMEOUT","VTOY_SECONDARY_BOOT_MENU"] | any(. == $k) | not)) ]
    + [ {"VTOY_DEFAULT_IMAGE": $img}, {"VTOY_MENU_TIMEOUT": "0"}, {"VTOY_SECONDARY_BOOT_MENU": "0"} ]
  )'
{ if [ -f "$JSON" ]; then cat "$JSON"; else echo '{}'; fi; } \
  | jq --arg img "$IMAGE" "$FILTER" > "$TMP" || { echo "ventoy.sh: could not merge $JSON (invalid JSON?)" >&2; exit 1; }
mv -f "$TMP" "$JSON"
sync

echo "ventoy.sh: $MP$IMAGE copied from $ISO"
echo "ventoy.sh: $JSON control: $(jq -c .control "$JSON")"

#!/usr/bin/env bash
# Starts luna on Xvfb (software renderer, temporary config and HOME), waits and saves the screen as PNG.
# Usage (inside the container): scripts/shot.sh <pt_BR|en> <file.png>
set -euo pipefail
LANG_CODE="${1:?usage: shot.sh <pt_BR|en> <file.png>}"
OUT="${2:?usage: shot.sh <pt_BR|en> <file.png>}"
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE/.."
cargo build -q
BIN="${CARGO_TARGET_DIR:-target}/debug/luna"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/home/.config/luna"
printf 'lang = "%s"\ntext_scale = 100\n' "$LANG_CODE" > "$TMP/home/.config/luna/prefs.toml"
printf 'renderer = "software"\n' > "$TMP/config.toml"

HOME="$TMP/home" LUNA_CONFIG="$TMP/config.toml" "$BIN" >"$TMP/luna.log" 2>&1 &
PID=$!
sleep 5
if ! kill -0 "$PID" 2>/dev/null; then
  echo "luna exited before the capture:" >&2; cat "$TMP/luna.log" >&2; exit 1
fi
xwd -root -silent | magick xwd:- "png:$OUT"
kill "$PID" 2>/dev/null || true
wait "$PID" 2>/dev/null || true
echo "capture: $OUT"

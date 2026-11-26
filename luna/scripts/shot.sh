#!/usr/bin/env bash
# Starts luna on Xvfb (software renderer, temporary config and HOME), presses the keys given, waits and saves the
# screen as PNG. Usage (inside the container):
#   scripts/shot.sh <pt_BR|en> <file.png> [key ...]
# Keys are xdotool key names (Down, Right, Return, Escape, Tab), sent in order. With SHOT_FAKE=1 Luna runs
# fake-moonlight and a test Moonlight.conf (two paired hosts, one unpaired); the FAKE_* variables are read by the
# fake (see fake-moonlight). SHOT_WAIT (seconds, default 1) is the pause after the keys, before the capture.
set -euo pipefail
LANG_CODE="${1:?usage: shot.sh <pt_BR|en> <file.png> [key ...]}"
OUT="${2:?usage: shot.sh <pt_BR|en> <file.png> [key ...]}"
shift 2
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE/.."
cargo build -q
BIN="${CARGO_TARGET_DIR:-target}/debug/luna"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/home/.config/luna"
printf 'lang = "%s"\ntext_scale = 100\n' "$LANG_CODE" > "$TMP/home/.config/luna/prefs.toml"
if [ -n "${SHOT_FAKE:-}" ]; then
  CONF="$TMP/Moonlight.conf"
  "$HERE/fake-moonlight" write-conf "$CONF"
  printf 'renderer = "software"\nmoonlight_bin = "%s"\nmoonlight_conf = "%s"\n' "$HERE/fake-moonlight" "$CONF" \
    > "$TMP/config.toml"
  export FAKE_MOONLIGHT_CONF="$CONF"
else
  printf 'renderer = "software"\n' > "$TMP/config.toml"
fi

HOME="$TMP/home" LUNA_CONFIG="$TMP/config.toml" "$BIN" >"$TMP/luna.log" 2>&1 &
PID=$!
sleep 5
if ! kill -0 "$PID" 2>/dev/null; then
  echo "luna exited before the capture:" >&2; cat "$TMP/luna.log" >&2; exit 1
fi
for key in "$@"; do
  xdotool key "$key"
  sleep 0.6
done
sleep "${SHOT_WAIT:-1}"
xwd -root -silent | magick xwd:- "png:$OUT"
kill "$PID" 2>/dev/null || true
wait "$PID" 2>/dev/null || true
echo "capture: $OUT"

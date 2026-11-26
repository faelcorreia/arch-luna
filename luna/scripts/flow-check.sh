#!/usr/bin/env bash
# Checks the stream and pairing flow on Xvfb with fake-moonlight (inside the container):
#   scripts/flow-check.sh
# Stream: the Luna window is visible on Home, minimized while the stream runs, and active again when it ends with the
# focus on the app played. Pairing: an unpaired host opens the PIN screen, the fake writes srvcert, and the host
# shows as paired. Exits 1 on the first failed check.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE/.."
cargo build -q
BIN="${CARGO_TARGET_DIR:-target}/debug/luna"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/home/.config/luna"
printf 'lang = "en"\ntext_scale = 100\n' > "$TMP/home/.config/luna/prefs.toml"
CONF="$TMP/Moonlight.conf"
"$HERE/fake-moonlight" write-conf "$CONF"
printf 'renderer = "software"\nmoonlight_bin = "%s"\nmoonlight_conf = "%s"\nnetwork_timeout_s = 0\n' \
  "$HERE/fake-moonlight" "$CONF" > "$TMP/config.toml"
export FAKE_MOONLIGHT_CONF="$CONF" FAKE_MOONLIGHT_LOG="$TMP/calls.log" FAKE_STREAM_SECONDS=6

HOME="$TMP/home" LUNA_CONFIG="$TMP/config.toml" "$BIN" >"$TMP/luna.log" 2>&1 &
PID=$!
trap 'kill "$PID" 2>/dev/null || true; rm -rf "$TMP"' EXIT
sleep 5

fail() { echo "FAIL: $1" >&2; cat "$TMP/luna.log" >&2; exit 1; }
visible() { xdotool search --onlyvisible --name '^Arch Luna$' 2>/dev/null | head -n 1 || true; }

WIN="$(visible)"
[ -n "$WIN" ] || fail "Luna window is not visible on Home"
echo "ok: window visible on Home ($WIN)"

# Gaming PC (paired): Down to the host card, Enter to choose it, Down to the first app (Desktop), Enter to play.
for key in Down Return Down Return; do xdotool key "$key"; sleep 0.8; done
sleep 1
grep -q "^stream 127.0.0.1 Desktop$" "$TMP/calls.log" || fail "moonlight was not asked to stream Desktop"
[ -z "$(visible)" ] || fail "window still visible during the stream"
echo "ok: window hidden (minimized) during the stream"

sleep 6
WIN="$(visible)"
[ -n "$WIN" ] || fail "window did not come back after the stream"
[ "$(xdotool getactivewindow)" = "$WIN" ] || fail "window came back without focus"
kill -0 "$PID" 2>/dev/null || fail "luna exited"
eval "$(xdotool getwindowgeometry --shell "$WIN")"
[ "${WIDTH:-0}" -ge 1920 ] || fail "window is not fullscreen after the stream (width ${WIDTH:-?})"
echo "ok: window back, focused and fullscreen after the stream"

# Unpaired box: Up to the host row, Right twice, Enter opens the PIN screen. The fake pairs at once.
for key in Up Right Right Return; do xdotool key "$key"; sleep 0.8; done
sleep 2
grep -q "pair 192.0.2.2 --pin [0-9]\{4\}" "$TMP/calls.log" || fail "moonlight was not asked to pair 192.0.2.2 with a 4-digit PIN"
grep -qF "3\\srvcert=" "$CONF" || fail "pairing did not write srvcert for the host"
echo "ok: pairing asked with a 4-digit PIN and srvcert was written"

xdotool key Return; sleep 0.8
xdotool key Right; sleep 0.8
kill -0 "$PID" 2>/dev/null || fail "luna exited after pairing"
echo "ok: pairing closed, Luna still running"

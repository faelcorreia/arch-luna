#!/usr/bin/env bash
# Checks the stream and pairing flow on Xvfb with fake-moonlight (inside the container):
#   scripts/flow-check.sh
# Stream: the Luna window is visible on Home, minimized while the stream runs, and active again when it ends with the
# focus on the app played; the stream hint (item 53) shows over the stream and leaves. Pairing: an unpaired host opens
# the PIN screen, the fake writes srvcert, and the host shows as paired. Exits 1 on the first failed check.
# It refuses to run outside dev-container.sh (item 64): on the host the windows would open on the real screen.
set -euo pipefail

# The environment check comes before the build, so a run outside the container fails at once (item 64). The marker is
# exported by dev-container.sh; /.dockerenv alone does not do, as the ISO build is a container too, with no Xvfb.
USE_DEV_CONTAINER="Use luna/scripts/dev-container.sh 'scripts/flow-check.sh'."
if [ "${LUNA_DEV_CONTAINER:-}" != 1 ]; then
  echo "flow-check: refusing to run outside the dev container (LUNA_DEV_CONTAINER is not set). $USE_DEV_CONTAINER" >&2
  exit 1
fi

# True when the X server on $DISPLAY is Xvfb: the display's socket belongs to a process named Xvfb. A real Xorg would
# put the windows on the host's screen. The display number is whatever dev-container.sh exported (:94 to :99, or any).
x_is_xvfb() {
  local num="${DISPLAY##*:}" sock inode pid fd
  num="${num%%.*}"
  sock="/tmp/.X11-unix/X$num"
  { [ -n "$num" ] && [ -S "$sock" ]; } || return 1
  inode="$(awk -v s="$sock" '$NF == s { print $(NF - 1) }' /proc/net/unix | head -n 1)"
  [ -n "$inode" ] || return 1
  for pid in $(pgrep -x Xvfb 2>/dev/null || true); do
    for fd in /proc/"$pid"/fd/*; do
      [ "$(readlink "$fd" 2>/dev/null)" = "socket:[$inode]" ] && return 0
    done
  done
  return 1
}
if ! x_is_xvfb; then
  echo "flow-check: refusing to run outside the dev container (no Xvfb on ${DISPLAY:-<DISPLAY unset>}). $USE_DEV_CONTAINER" >&2
  exit 1
fi

HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE/.."
cargo build -q
BIN="${CARGO_TARGET_DIR:-target}/debug/luna"

. "$HERE/fake-applist.sh"
TMP="$(mktemp -d)"
trap 'fake_applist_stop; rm -rf "$TMP"' EXIT
mkdir -p "$TMP/home/.config/luna"
printf 'lang = "en"\ntext_scale = 100\n' > "$TMP/home/.config/luna/prefs.toml"
CONF="$TMP/Moonlight.conf"
# Gaming PC's apps (Desktop first) come from the dev server, which writes the conf when it listens.
fake_applist_start "$CONF" "$TMP"
printf 'renderer = "software"\nmoonlight_bin = "%s"\nmoonlight_conf = "%s"\nnetwork_timeout_s = 0\n' \
  "$HERE/fake-moonlight" "$CONF" > "$TMP/config.toml"
export FAKE_MOONLIGHT_CONF="$CONF" FAKE_MOONLIGHT_LOG="$TMP/calls.log" FAKE_STREAM_SECONDS=6

HOME="$TMP/home" LUNA_CONFIG="$TMP/config.toml" "$BIN" >"$TMP/luna.log" 2>&1 &
PID=$!
trap 'kill "$PID" 2>/dev/null || true; fake_applist_stop; rm -rf "$TMP"' EXIT
sleep 5

fail() { echo "FAIL: $1" >&2; cat "$TMP/luna.log" >&2; exit 1; }
visible() { xdotool search --onlyvisible --name '^Arch Luna$' 2>/dev/null | head -n 1 || true; }
hint() { xdotool search --onlyvisible --name '^Arch Luna stream hint$' 2>/dev/null | head -n 1 || true; }
fake_window() { xdotool search --name '^Fake stream$' 2>/dev/null | head -n 1 || true; }

WIN="$(visible)"
[ -n "$WIN" ] || fail "Luna window is not visible on Home"
echo "ok: window visible on Home ($WIN)"

# Gaming PC (paired): Down to the host card, Enter to choose it, Down to the first app (Desktop), Enter to play.
for key in Down Return Down Return; do xdotool key "$key"; sleep 0.8; done
sleep 1
grep -q "^stream 127.0.0.1 Desktop$" "$TMP/calls.log" || fail "moonlight was not asked to stream Desktop"
[ -z "$(visible)" ] || fail "window still visible during the stream"
echo "ok: window hidden (minimized) during the stream"

# Stream hint (item 53): the band is up over the stream, the stream keeps the focus and stays fullscreen.
HINT="$(hint)"
[ -n "$HINT" ] || fail "stream hint is not visible during the stream"
FAKE="$(fake_window)"
[ -n "$FAKE" ] || fail "the fake stream window is gone during the stream"
[ "$(xdotool getactivewindow)" = "$FAKE" ] || fail "the stream hint took the focus from the stream"
STATE="$(xprop -id "$FAKE" _NET_WM_STATE)"
[[ "$STATE" == *_NET_WM_STATE_FULLSCREEN* ]] || fail "the stream left fullscreen while the hint was up"
echo "ok: stream hint is up over the stream, which keeps the focus and stays fullscreen"

sleep 6
[ -z "$(hint)" ] || fail "stream hint is still up after the stream"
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

# Overlay during a stream (item 16). Select+Start held is a test hook here: LUNA_DEBUG_OVERLAY=<s> opens the overlay
# that long into the stream. Luna is raised over the fake stream window (a fullscreen xterm), so it is on top of the
# stacking order and has the focus; Back to game hides it and gives the focus back to the stream window.
kill "$PID" 2>/dev/null || true
wait "$PID" 2>/dev/null || true
top_window() { xprop -root _NET_CLIENT_LIST_STACKING | sed 's/.*# //' | tr -d ' ' | tr ',' '\n' | tail -n 1; }
hex() { printf '0x%x' "$1"; }

# Starts Luna with fake-moonlight: the stream runs $1 seconds and the overlay opens $2 seconds into it. Sets LPID.
# A new config per run would be no different, so all runs share $TMP/config.toml and the pairing conf (already paired).
overlay_run() {
  : > "$TMP/calls.log"
  FAKE_STREAM_SECONDS="$1" LUNA_DEBUG_OVERLAY="$2" HOME="$TMP/home" LUNA_CONFIG="$TMP/config.toml" \
    "$BIN" >"$TMP/luna-overlay.log" 2>&1 &
  LPID=$!
  sleep 5
  for key in Down Return Down Return; do xdotool key "$key"; sleep 0.8; done
  grep -q "^stream 127.0.0.1 Desktop$" "$TMP/calls.log" || fail "overlay: moonlight was not asked to stream Desktop"
}
# Stops Luna and any fake stream a scenario left running (a stream that Back to game kept going).
overlay_stop() {
  kill "$LPID" 2>/dev/null || true
  wait "$LPID" 2>/dev/null || true
  pkill -f "Fake stream" 2>/dev/null || true
  pkill -f "fake-moonlight stream" 2>/dev/null || true
  sleep 1
}
keys() { for key in "$@"; do xdotool key "$key"; sleep 0.6; done; }

# A: the overlay raises Luna over the stream; Back to game hides Luna and gives the stream the focus back.
overlay_run 40 3
sleep 1
[ -z "$(visible)" ] || fail "overlay: Luna is visible during the stream before the overlay"
sleep 4
WIN="$(visible)"
[ -n "$WIN" ] || fail "overlay: Luna is not up after the overlay request"
[ "$(xdotool getactivewindow)" = "$WIN" ] || fail "overlay: Luna is up without the focus"
[ "$(top_window)" = "$(hex "$WIN")" ] || fail "overlay: Luna is not on top of the stream window"
kill -0 "$LPID" 2>/dev/null || fail "overlay: luna exited"
echo "ok: overlay raises Luna on top with the focus"
keys Return # Back to game
sleep 1.5
[ -z "$(visible)" ] || fail "overlay: Luna still visible after Back to game"
FAKE="$(fake_window)"
[ -n "$FAKE" ] || fail "overlay: the fake stream window is gone after Back to game"
[ "$(xdotool getactivewindow)" = "$FAKE" ] || fail "overlay: the stream did not get the focus back"
echo "ok: Back to game hides Luna and gives the focus to the stream window"
overlay_stop

# B: the overlay's End stream ends the local stream (SIGTERM): the stream window closes, nothing is quit on the PC,
# and Luna is back, on the apps.
overlay_run 40 3
sleep 4
keys Down Down Down Down Return # End stream
sleep 2
[ -z "$(fake_window)" ] || fail "end stream: the stream window is still there"
WIN="$(visible)"
[ -n "$WIN" ] || fail "end stream: Luna is not visible after the stream ended"
[ "$(xdotool getactivewindow)" = "$WIN" ] || fail "end stream: Luna has no focus after the stream ended"
! grep -q "^quit " "$TMP/calls.log" || fail "end stream: moonlight quit was called (the game must keep running)"
kill -0 "$LPID" 2>/dev/null || fail "end stream: luna exited"
echo "ok: End stream ends the local stream and Luna is back on top with the focus"
overlay_stop

# C: Quit game on the PC ends the stream and then runs `moonlight quit <host>`.
overlay_run 40 3
sleep 4
keys Down Down Down Down Down Return # Quit game on the PC
sleep 2
grep -q "^quit 127.0.0.1$" "$TMP/calls.log" || fail "quit game: moonlight quit was not called for the host"
[ -z "$(fake_window)" ] || fail "quit game: the stream window is still there"
[ -n "$(visible)" ] || fail "quit game: Luna is not visible after the quit"
echo "ok: Quit game ends the stream and asks moonlight quit for the host"
overlay_stop

# D: a stream that ends with the overlay up closes the overlay and Luna is back on the apps.
overlay_run 9 3
sleep 4
[ -n "$(visible)" ] || fail "stream ended: Luna not up with the overlay"
sleep 7
[ -z "$(fake_window)" ] || fail "stream ended: the stream window is still there"
[ -n "$(visible)" ] || fail "stream ended: Luna is not visible when the stream ended with the overlay up"
[ "$(xdotool getactivewindow)" = "$(visible)" ] || fail "stream ended: Luna has no focus when the stream ended"
kill -0 "$LPID" 2>/dev/null || fail "stream ended: luna exited"
echo "ok: a stream that ends with the overlay up leaves Luna on the apps, focused"
overlay_stop

# E: pairing (item 4 epic notes): a pairing that does not finish in pair_timeout_s is killed and Luna goes on; B then
# yes cancels a pairing and kills its child only. Each has its own unpaired conf, so the first run's srvcert is not there.
PCONF="$TMP/Moonlight-pair.conf"
"$HERE/fake-moonlight" write-conf "$PCONF"
printf 'renderer = "software"\nmoonlight_bin = "%s"\nmoonlight_conf = "%s"\nnetwork_timeout_s = 0\npair_timeout_s = 2\n' \
  "$HERE/fake-moonlight" "$PCONF" > "$TMP/config-pair.toml"
pair_run() {
  : > "$TMP/calls.log"
  FAKE_MOONLIGHT_CONF="$PCONF" FAKE_PAIR_SECONDS=30 HOME="$TMP/home" LUNA_CONFIG="$TMP/config-pair.toml" \
    "$BIN" >"$TMP/luna-pair.log" 2>&1 &
  LPID=$!
  sleep 5
  keys Down Right Right Return # the unpaired box (a fresh Luna starts on the tab bar): pair
  sleep 1
  grep -q "pair 192.0.2.2 --pin [0-9]\{4\}" "$TMP/calls.log" || fail "pairing: moonlight was not asked to pair"
}
pair_run
sleep 4
kill -0 "$LPID" 2>/dev/null || fail "pairing timeout: luna exited"
! pgrep -f "fake-moonlight pair 192.0.2.2" >/dev/null || fail "pairing timeout: the pairing child was not killed"
! grep -qF "3\\srvcert=" "$PCONF" || fail "pairing timeout: srvcert was written"
echo "ok: a pairing past pair_timeout_s is killed and Luna goes on"
keys Return # close the timed-out screen
overlay_stop

pair_run
keys Escape Return # B, then yes: cancel
sleep 1
kill -0 "$LPID" 2>/dev/null || fail "pairing cancel: luna exited"
! pgrep -f "fake-moonlight pair 192.0.2.2" >/dev/null || fail "pairing cancel: the pairing child was not killed"
! grep -qF "3\\srvcert=" "$PCONF" || fail "pairing cancel: srvcert was written"
echo "ok: B then yes cancels a pairing, kills its child and writes nothing"
overlay_stop
echo "flow-check: all checks passed"

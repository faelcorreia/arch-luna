#!/usr/bin/env bash
# Starts luna on Xvfb (software renderer, temporary config and HOME), presses the keys given, waits and saves the
# screen as PNG. Usage (inside the container):
#   scripts/shot.sh <lang> <file.png> [key ...]
# <lang> is a code of `config::LANGS` (en, pt_BR, es, ru, de, fr, pl, tr; item 26).
# Keys are xdotool key names (Down, Right, Return, Escape, Tab), sent in order. With SHOT_FAKE=1 Luna runs
# fake-moonlight and a test Moonlight.conf (Gaming PC paired with apps, one more paired host, one unpaired); the apps
# come from the dev server on 127.0.0.1:47984 (fake-applist.sh), which writes that conf. FAKE_HOST_ONLINE=1 also starts
# a stub `GET /serverinfo` on 127.0.0.1:47989, so Gaming PC shows Online. The FAKE_* variables are read by the fake
# (see fake-moonlight). SHOT_WAIT (seconds, default 1) is the pause after the keys, before the capture.
# SHOT_NET_TIMEOUT (seconds, default 0 = no boot Wi-Fi screen) is network_timeout_s. SHOT_NET=fake runs the fake
# NetworkManager (`cargo test serve_for_screenshots`) on the session bus and points Luna's system bus at it; it needs
# the whole call under `dbus-run-session`. FAKE_NM_ONLINE=1 starts the fake connected to "Casa 5G".
# SHOT_BT=fake runs the fake BlueZ (`serve_for_bt_screenshots`) on the session bus, the same way; without it Luna has
# no system bus and shows "No Bluetooth adapter". Bluetooth screen: `Tab Down Down Down Down Return` opens it.
# With SHOT_BT=fake, FAKE_BT_APPEAR=1 brings a controller into range, which the auto-pairing pairs (the notice on
# Home). Settings row 5 (pairing of controllers): `Tab Down Down Down Down Down Down`.
# SHOT_SCALE (100, 125 or 150, default 100) is the text size of the preferences. System screen (Settings row 8):
# `Tab Down Down Down Down Down Down Down Down Down Return`; Enter there saves the diagnostics (diag.txt on the boot stick; with no stick, the screen says so).
# SHOT_LANG_UNSET=1 saves no language (the picker shows with no vault). SHOT_VAULT=locked|none puts a fake boot stick
# (vault-fixture.sh): locked is a vault file (password "shot-pw") and the first screen is the password screen; none is a
# stick with no file. Password screen: the keyboard is open at once. Delete confirmation: `Down Down Down Return` after
# the keyboard is closed (Cancel key). Power off confirmation: `Tab Tab Down Return`. Save settings: Settings row 9 is
# `Tab Down x10 Return`. Language picker: SHOT_LANG_UNSET=1 with no vault.
# SHOT_TOASTS=1 starts Luna with LUNA_TOAST_DEMO=1: three toasts at start (controller, device, output), and a shorter
# wait before the capture, since a toast lasts 4 s. Use SHOT_FAKE=1 with it to have hosts under them.
set -euo pipefail
LANG_CODE="${1:?usage: shot.sh <lang> <file.png> [key ...]}"
OUT="${2:?usage: shot.sh <lang> <file.png> [key ...]}"
shift 2
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE/.."
cargo build -q
BIN="${CARGO_TARGET_DIR:-target}/debug/luna"
START=5
if [ -n "${SHOT_TOASTS:-}" ]; then
  export LUNA_TOAST_DEMO=1
  START=1
fi

. "$HERE/fake-applist.sh"
TMP="$(mktemp -d)"
trap 'fake_applist_stop; fake_serverinfo_stop; rm -rf "$TMP"' EXIT
mkdir -p "$TMP/home/.config/luna"
if [ -n "${SHOT_LANG_UNSET:-}" ]; then
  # No language saved: the language picker comes first when there is no vault (item 18).
  printf 'text_scale = %s\n' "${SHOT_SCALE:-100}" > "$TMP/home/.config/luna/prefs.toml"
else
  printf 'lang = "%s"\ntext_scale = %s\n' "$LANG_CODE" "${SHOT_SCALE:-100}" > "$TMP/home/.config/luna/prefs.toml"
fi
if [ -n "${SHOT_FAKE:-}" ]; then
  CONF="$TMP/Moonlight.conf"
  # The apps of Gaming PC come from the dev server, which writes the conf (identity and pinned srvcert) when it listens.
  fake_applist_start "$CONF" "$TMP"
  # FAKE_HOST_ONLINE=1: the stub serverinfo of Gaming PC (127.0.0.1) answers, so its card says Online.
  if [ -n "${FAKE_HOST_ONLINE:-}" ]; then
    fake_serverinfo_start "$TMP"
  fi
  printf 'renderer = "software"\nmoonlight_bin = "%s"\nmoonlight_conf = "%s"\n' "$HERE/fake-moonlight" "$CONF" \
    > "$TMP/config.toml"
  export FAKE_MOONLIGHT_CONF="$CONF"
else
  printf 'renderer = "software"\n' > "$TMP/config.toml"
fi

printf 'network_timeout_s = %s\n' "${SHOT_NET_TIMEOUT:-0}" >> "$TMP/config.toml"
# SHOT_VAULT=locked: a boot stick with a vault file (password "shot-pw"), so the first screen is the password screen;
# SHOT_VAULT=none: a boot stick with no file (the Save settings explanation has a place to show).
if [ -n "${SHOT_VAULT:-}" ]; then
  . "$HERE/vault-fixture.sh"
  vault_stick "$TMP/stick"
  [ "$SHOT_VAULT" = locked ] && vault_file "$TMP/stick" "shot-pw" "$LANG_CODE"
  printf '%s\n' "$VAULT_CONFIG_LINE" >> "$TMP/config.toml"
fi

NM_PID=""
if [ "${SHOT_NET:-}" = "fake" ]; then
  [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ] || { echo "SHOT_NET=fake needs dbus-run-session" >&2; exit 1; }
  FAKE_NM_SECONDS=120 cargo test -q serve_for_screenshots -- --ignored >"$TMP/fake-nm.log" 2>&1 &
  NM_PID=$!
  # The fake claims its name a moment after the build; Luna reads the system bus, which is the session bus here.
  sleep 4
  export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
fi

BT_PID=""
if [ "${SHOT_BT:-}" = "fake" ]; then
  [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ] || { echo "SHOT_BT=fake needs dbus-run-session" >&2; exit 1; }
  FAKE_BT_SECONDS=120 cargo test -q serve_for_bt_screenshots -- --ignored >"$TMP/fake-bt.log" 2>&1 &
  BT_PID=$!
  sleep 4
  export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
fi

HOME="$TMP/home" LUNA_CONFIG="$TMP/config.toml" "$BIN" >"$TMP/luna.log" 2>&1 &
PID=$!
sleep "$START"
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
fake_serverinfo_stop
if [ -n "$NM_PID" ]; then kill "$NM_PID" 2>/dev/null || true; wait "$NM_PID" 2>/dev/null || true; fi
if [ -n "$BT_PID" ]; then kill "$BT_PID" 2>/dev/null || true; wait "$BT_PID" 2>/dev/null || true; fi
echo "capture: $OUT"

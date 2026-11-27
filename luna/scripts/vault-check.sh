#!/usr/bin/env bash
# The vault end to end (item 18) on the dev container: a fake boot stick (vault-fixture.sh, MOON_USB=<tmp>), fake-moonlight
# and Luna driven with xdotool. Steps: Settings > Save settings creates the vault (the password typed twice on the virtual
# keyboard); a pairing fires ConfigDirty and the autosave rewrites the file (its mtime changes); the file opens with the
# real `openssl` (the password goes on stdin, in this test only) and holds the pairing and the preferences; Luna restarts
# with the password screen first, a wrong password only shows the error, and the right one restores the preferences.
# Inside the container, under a D-Bus session:
#   luna/scripts/dev-container.sh 'dbus-run-session -- scripts/vault-check.sh'
# Screenshots go to /shots (the host's luna-shots folder). Exit 1 when a check fails.
set -uo pipefail
cd "$(dirname "$0")/.."
HERE="$(pwd)/scripts"
SHOTS=/shots
PASSWORD=vaultpw
FAILS=0

check() { # check <what> <command...>
  if "${@:2}"; then echo "ok: $1"; else echo "FAIL: $1"; FAILS=$((FAILS + 1)); tail -n 20 "$TMP/luna.log" 2>/dev/null | sed 's/^/    log: /'; fi
}
key() { xdotool key "$@"; sleep 0.6; }
type_pw() { xdotool type --delay 60 "$1"; sleep 0.5; }
snap() { xwd -root -silent | magick xwd:- "png:$SHOTS/$1.png"; echo "capture: $SHOTS/$1.png"; }
alive() { kill -0 "$LUNA_PID" 2>/dev/null; }
pref_has() { grep -q "^$1 = $2" "$HOME_DIR/.config/luna/prefs.toml" 2>/dev/null; }
mtime() { stat -c %.9Y "$STICK/usb/moonlight/conf.tar.enc" 2>/dev/null || echo 0; }
wait_for_file() { # wait_for_file <seconds>: the vault file is on the stick
  local i
  for i in $(seq "$1"); do [ -f "$STICK/usb/moonlight/conf.tar.enc" ] && return 0; sleep 1; done
  return 1
}
# The keyboard's OK key: from the first key, Down to the bottom row (it stops there), then Right to OK.
ok_key() { key Down Down Down Down; for _ in 1 2 3 4 5 6; do key Right; done; key Return; }
# Opens the virtual keyboard's OK with the password typed: the owner's answer comes after.
confirm_pw() { type_pw "$1"; ok_key; }

TMP=$(mktemp -d)
LUNA_PID=""
trap '[ -n "$LUNA_PID" ] && kill "$LUNA_PID" 2>/dev/null; rm -rf "$TMP"' EXIT

. "$HERE/vault-fixture.sh"
STICK="$TMP/stick"
HOME_DIR="$TMP/root/root"
CONF="$HOME_DIR/.config/Moonlight Game Streaming Project/Moonlight.conf"
mkdir -p "$HOME_DIR/.config/luna" "$(dirname "$CONF")"
vault_stick "$STICK"
export MOON_ROOT="$TMP/root"          # the vault restores under this root: Luna's HOME is $MOON_ROOT/root
printf 'lang = "en"\ntext_scale = 100\n' > "$HOME_DIR/.config/luna/prefs.toml"
"$HERE/fake-moonlight" write-conf "$CONF"
export FAKE_MOONLIGHT_CONF="$CONF" FAKE_MOONLIGHT_LOG="$TMP/calls.log" FAKE_STREAM_SECONDS=6
printf 'renderer = "software"\nmoonlight_bin = "%s"\nmoonlight_conf = "%s"\nnetwork_timeout_s = 0\n%s\n' \
  "$HERE/fake-moonlight" "$CONF" "$VAULT_CONFIG_LINE" > "$TMP/config.toml"
cargo build -q || { echo "FAIL: build"; exit 1; }
BIN="${CARGO_TARGET_DIR:-target}/debug/luna"

# start: Luna with its HOME (the vault restores into MOON_ROOT/root), on the X display; waits for its first read.
start() {
  HOME="$HOME_DIR" LUNA_CONFIG="$TMP/config.toml" "$BIN" >"$TMP/luna.log" 2>&1 &
  LUNA_PID=$!
  sleep 5
}
stop() {
  kill "$LUNA_PID" 2>/dev/null; wait "$LUNA_PID" 2>/dev/null; LUNA_PID=""
}

echo "== 1. Settings > Save settings creates the vault"
start
check "Luna runs with no vault yet (the Home screen, no password)" alive
key Tab                                # Settings (its item 0 is the language)
key Down                               # text size
key Right                              # 125%: a preference that the vault must bring back
for _ in 1 2 3 4 5 6 7 8; do key Down; done            # item 9: Save settings
key Return; sleep 1; snap vault-save-explain-en
key Return; sleep 1                    # Continue: a new password
confirm_pw "$PASSWORD"                 # first time
sleep 1; snap vault-create-repeat-en
confirm_pw "$PASSWORD"                 # again, the same
check "the file is written to the stick" wait_for_file 10
check "the file is the openssl format (Salted__)" bash -c "head -c 8 '$STICK/usb/moonlight/conf.tar.enc' | grep -q Salted"

echo "== 2. a pairing fires ConfigDirty and the autosave rewrites the file"
before=$(mtime)
for _ in $(seq 10); do key Up; done; key Left          # back to Home (the tab bar, then Home)
key Down; key Right; key Right; key Return   # the unpaired host: the PIN screen, the fake pairs at once
sleep 8
check "the pairing wrote srvcert" grep -qF '3\srvcert=' "$CONF"
check "the file's mtime changed after the pairing" bash -c "[ \$(stat -c %.9Y '$STICK/usb/moonlight/conf.tar.enc') != '$before' ]"
check "Luna still runs" alive
stop

echo "== 3. the file opens with openssl and holds the pairing and the preferences"
LISTING=$(printf '%s' "$PASSWORD" | openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -md sha256 -pass stdin \
  -in "$STICK/usb/moonlight/conf.tar.enc" 2>/dev/null | tar -xO -f - 'root/.config/Moonlight Game Streaming Project/Moonlight.conf' 2>/dev/null)
check "openssl opens it with the password and the pairing is inside" bash -c "printf '%s' '$LISTING' | grep -qF 'srvcert='"
check "openssl with another password refuses it" bash -c "! printf 'nope' | openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -md sha256 -pass stdin -in '$STICK/usb/moonlight/conf.tar.enc' 2>/dev/null | tar -t >/dev/null 2>&1"

echo "== 4. restart: the password screen first, a wrong password shows the error, the right one restores"
printf 'lang = "en"\ntext_scale = 100\n' > "$HOME_DIR/.config/luna/prefs.toml"   # the preferences the vault must replace
start
check "Luna starts on the password screen (the keyboard is open)" alive
confirm_pw "wrongpw"
sleep 2; snap vault-wrong-en
check "a wrong password keeps Luna running" alive
check "and does not change the preferences" pref_has text_scale 100
key Return; sleep 1                    # the password row opens the keyboard again
snap vault-reopen-en
confirm_pw "$PASSWORD"
sleep 3; snap vault-open-home-en
check "the right password restores the preferences (text size 125)" pref_has text_scale 125
check "Luna runs after the restore" alive
stop

echo
if [ "$FAILS" -eq 0 ]; then echo "vault-check: all checks passed"; else echo "vault-check: $FAILS failed"; fi
[ "$FAILS" -eq 0 ]

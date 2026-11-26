#!/usr/bin/env bash
# Audio and Display on the dev container: a PipeWire session with two null sinks (one named as HDMI, one as a
# Bluetooth headset), the moon-display script of the ISO build, and Luna driven with xdotool. Checks the outputs with
# `pactl get-default-sink` / `pactl get-sink-volume` and the preferences file, and saves the screens of the run.
# Inside the container, under a D-Bus session:
#   luna/scripts/dev-container.sh 'dbus-run-session -- scripts/audio-check.sh'
# Screenshots go to /shots (the host's luna-shots folder). Exit 1 when a check fails.
set -uo pipefail
cd "$(dirname "$0")/.."
export XDG_RUNTIME_DIR=/tmp/xdg-luna
mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
SHOTS=/shots
HDMI=alsa_output.pci-0000_01_00.1.hdmi-stereo
BT=bluez_output.AA_BB_CC_DD_EE_FF.1
ANALOG=alsa_output.pci-0000_00_1f.3.analog-stereo
FAILS=0

check() { # check <what> <command...>
  if "${@:2}"; then echo "ok: $1"; else echo "FAIL: $1"; FAILS=$((FAILS + 1)); tail -n 20 "$TMP/luna.log" 2>/dev/null | sed 's/^/    log: /'; fi
}
wait_for() { # wait_for <seconds> <command...>: true when the command is true within the time
  local i
  for i in $(seq "$1"); do "${@:2}" && return 0; sleep 1; done
  return 1
}
default_is() { [ "$(pactl get-default-sink 2>/dev/null)" = "$1" ]; }
pref_has() { grep -q "^$1 = \"$2\"" "$TMP/home/.config/luna/prefs.toml" 2>/dev/null; }
key() { xdotool key "$@"; sleep 0.7; }
snap() { xwd -root -silent | magick xwd:- "png:$SHOTS/$1.png"; echo "capture: $SHOTS/$1.png"; }
alive() { kill -0 "$LUNA_PID" 2>/dev/null; }

TMP=$(mktemp -d)
LUNA_PID=""
trap '[ -n "$LUNA_PID" ] && kill "$LUNA_PID" 2>/dev/null; rm -rf "$TMP"' EXIT

# PipeWire session: the PulseAudio socket is in XDG_RUNTIME_DIR, the same for Luna's pactl calls.
pipewire >/tmp/pw.log 2>&1 &
sleep 1
pipewire-pulse >/tmp/pwp.log 2>&1 &
wireplumber >/tmp/wp.log 2>&1 &
sleep 3
pactl load-module module-null-sink sink_name="$HDMI" sink_properties=device.description=HDMI-test >/dev/null
pactl load-module module-null-sink sink_name="$BT" sink_properties=device.description=Fone-test >/dev/null
pactl load-module module-null-sink sink_name="$ANALOG" sink_properties=device.description=Speakers-test >/dev/null
# The moon-display script, taken from the ISO build (the same file the ISO installs).
sed -n "/cat > \$A\/usr\/local\/bin\/moon-display <<'EOF'/,/^EOF\$/p" /repo/iso/build.sh | sed '1d;$d' > /usr/local/bin/moon-display
chmod +x /usr/local/bin/moon-display
printf 'renderer = "software"\nnetwork_timeout_s = 0\nmoon_display = "/usr/local/bin/moon-display"\n' > "$TMP/config.toml"
cargo build -q || { echo "FAIL: build"; exit 1; }
BIN="${CARGO_TARGET_DIR:-target}/debug/luna"

# start <prefs text>: Luna with its own HOME and prefs, on the X display; waits for its first read.
start() {
  mkdir -p "$TMP/home/.config/luna"
  printf '%s' "$1" > "$TMP/home/.config/luna/prefs.toml"
  HOME="$TMP/home" LUNA_CONFIG="$TMP/config.toml" "$BIN" >"$TMP/luna.log" 2>&1 &
  LUNA_PID=$!
  sleep 5
}
stop() {
  kill "$LUNA_PID" 2>/dev/null; wait "$LUNA_PID" 2>/dev/null; LUNA_PID=""
}

echo "== 1. no preference: a new HDMI output becomes the default"
start 'lang = "en"
'
check "Luna runs" alive
wait_for 8 default_is "$HDMI"; check "HDMI is the default at start" default_is "$HDMI"
# Settings row 6 (Audio): Tab keeps the focus on the tab bar, then seven Down presses reach it.
key Tab; for _ in 1 2 3 4 5 6 7; do key Down; done; sleep 1; snap settings-en; key Return
sleep 1; snap audio-en
# Rows: 0 HDMI-test, 1 Fone-test, 2 Speakers-test, 3 Volume, 4 Mute, 5 Test sound, 6 Back to HDMI (on a headset).
key Down; key Down; key Return               # row 2: Speakers-test
check "a chosen output is the default" wait_for 5 default_is "$ANALOG"
check "and it is saved as the preference" wait_for 5 pref_has audio_sink "$ANALOG"
key Up; key Return                           # row 1: the Bluetooth-named headset
check "a headset output is the default" wait_for 5 default_is "$BT"
key Down; key Down                           # row 3: volume, 100 to 150
key Right; key Right; key Right; key Right; key Right
check "volume is 150%" wait_for 5 bash -c "pactl get-sink-volume @DEFAULT_SINK@ | grep -q '150%'"
key Down; key Return                         # row 4: mute on
check "mute is on" wait_for 5 bash -c "pactl get-sink-mute @DEFAULT_SINK@ | grep -q yes"
key Return                                   # mute off
check "mute is off again" wait_for 5 bash -c "pactl get-sink-mute @DEFAULT_SINK@ | grep -q no"
key Down; key Return                         # row 5: test sound
sleep 1; snap audio-bt-output
check "test sound left Luna running" alive
key Down; key Return                         # row 6: Back to HDMI
check "Back to HDMI makes HDMI the default" wait_for 5 default_is "$HDMI"
check "and the preference says HDMI" wait_for 5 pref_has audio_sink "$HDMI"
key Escape                                   # back to Settings, on row 6
key Down; key Return                         # Settings row 7: Display
sleep 1; snap display-en
key Return                                   # the only screen (Only), not the detect row
check "Only the screen saves the mode" wait_for 5 pref_has display_mode only
key Down; key Return                         # detect again
check "Detect screens saves auto" wait_for 5 pref_has display_mode auto
key Escape; key Escape
check "Luna still running after the audio and display checks" alive
stop
check "no audio or display error in the log" bash -c "! grep -q 'luna: audio\|luna: display' '$TMP/luna.log'"

echo "== 2. a preference beats the HDMI rule"
start "lang = \"en\"
audio_sink = \"$ANALOG\"
display_mode = \"only\"
display_output = \"screen\"
"
check "the chosen output is the default, not HDMI" wait_for 8 default_is "$ANALOG"
check "the start applied the display mode (no error in the log)" bash -c "! grep -q 'luna: display' '$TMP/luna.log'"
stop

echo "== 3. a new HDMI output while Luna runs becomes the default (the event wakes the owner)"
start 'lang = "en"
'
pactl load-module module-null-sink sink_name=alsa_output.pci-0000_02_00.1.hdmi-stereo sink_properties=device.description=HDMI-second >/dev/null
check "a new HDMI output becomes the default" wait_for 10 default_is alsa_output.pci-0000_02_00.1.hdmi-stereo
stop

echo "== 4. Portuguese screens"
start 'lang = "pt_BR"
'
key Tab; for _ in 1 2 3 4 5 6 7; do key Down; done; sleep 1; snap settings-pt_BR; key Return
sleep 1; snap audio-pt_BR
key Escape; key Down; key Return
sleep 1; snap display-pt_BR
stop

echo "== 5. the Settings list at a large text size (the last rows must stay on screen)"
start 'lang = "en"
text_scale = 150
'
key Tab; for _ in 1 2 3 4 5 6 7 8; do key Down; done; sleep 1; snap settings-en-150
stop

echo "failed checks: $FAILS"
[ "$FAILS" -eq 0 ]

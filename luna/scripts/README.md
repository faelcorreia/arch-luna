# Luna scripts

- `dev-container.sh '<command>'`: runs the command in an `archlinux:latest` container with the repo mounted at `/repo/luna`,
  Xvfb on `:99` and openbox running. Cargo cache in `$MOON_ISO_DATA/cargo`, build target in
  `$MOON_ISO_DATA/luna-target`, screenshots in `$MOON_ISO_DATA/luna-shots` (default `/mnt/Data/Apps/moonlight-iso`).
  Ex.: `luna/scripts/dev-container.sh 'cargo test && cargo build --release'`.
- `shot.sh <pt_BR|en> <file.png> [key ...]`: starts `luna` on X with `renderer = "software"`, temporary config and HOME,
  presses the xdotool keys given (`Down`, `Return`, `Escape`...), waits and saves the screen with `xwd` + `magick`.
  `SHOT_FAKE=1` runs `fake-moonlight` with a test `Moonlight.conf`; `FAKE_*` variables drive the fake (see its header).
  Runs inside the container: `luna/scripts/dev-container.sh 'scripts/shot.sh pt_BR /shots/pt_BR.png'`.
  `SHOT_SCALE=150` sets the text size of the preferences (100, 125 or 150; default 100). System screen (Settings row 8,
  item 29): `Tab Down Down Down Down Down Down Down Down Down Return`; Up and Down scroll its facts, Return runs `moon-diag`
  (not installed in the container: "moon-diag is not installed"). Without `vainfo` the decode is unknown; the warning shows
  when every codec is known not to decode (`pacman -S libva-utils` in the container, with no VA-API driver).
  `SHOT_NET_TIMEOUT=10` turns on the boot Wi-Fi check (`network_timeout_s`; the default 0 keeps it off, so Home is
  shown). `SHOT_NET=fake` runs the fake NetworkManager (`cargo test serve_for_screenshots -- --ignored`) on the session
  bus and points Luna's system bus at it; it needs the call under `dbus-run-session`, and `FAKE_NM_ONLINE=1` starts it
  connected to "Casa 5G". Wi-Fi screen: `Tab Down Down Down Return` opens it from Settings; `Return` on a secured
  network opens the password keyboard. Network screen: `Tab Down Down Down Down Return` (details); `Return` on Configure IP,
  `Down Return` on Manual IP, then `Return` on the form opens the Manual IP form; `Down Return` on the details is the
  connection test. With `SHOT_NET=fake FAKE_NM_ONLINE=1` the link is "Casa 5G" (DHCP, gateway 192.168.0.1). Example:
  `luna/scripts/dev-container.sh 'dbus-run-session -- bash -c "SHOT_NET=fake SHOT_NET_TIMEOUT=10 SHOT_WAIT=8 scripts/shot.sh en /shots/boot.png"'`.
- `flow-check.sh`: with `fake-moonlight`, checks that the window is minimized during a stream and comes back focused and
  fullscreen with the app played, and that pairing writes `srvcert`. Its config has `network_timeout_s = 0`, so the boot
  Wi-Fi screen does not cover Home. Item 16 (overlay): `LUNA_DEBUG_OVERLAY` opens the overlay in the stream; the checks
  are that Luna is on top with the focus (`_NET_CLIENT_LIST_STACKING`, `getactivewindow`), Back to game hides it and gives
  the stream the focus, End stream closes the stream window without `moonlight quit`, Quit game calls `moonlight quit`,
  and a stream that ends with the overlay up leaves Luna focused. Pairing: a pairing past `pair_timeout_s` is killed, and
  B then yes cancels one. Exits 1 on the first failure. Inside the container:
  `luna/scripts/dev-container.sh 'scripts/flow-check.sh'`.
- Item 14 (auto-pairing): `SHOT_BT=fake` shows Home with the "No controller" banner; add `FAKE_BT_APPEAR=1` for the
  "Controller paired" notice. Settings row 5 is `Tab Down Down Down Down Down Down`.
- Item 30 (toasts): `SHOT_FAKE=1 SHOT_TOASTS=1 scripts/shot.sh pt_BR /shots/toasts.png` (and `en`) draws three toasts over
  Home (the demo knob `LUNA_TOAST_DEMO`); they last 4 s, so the capture is taken soon after start.
- Item 15 (audio and screens): `dev-container.sh 'dbus-run-session -- scripts/audio-check.sh'` starts PipeWire with two null
  sinks (one named as HDMI, one as a headset), installs the `moon-display` of the ISO build, and drives Luna with xdotool:
  the default output, the saved preferences (`prefs.toml` in a temporary HOME), volume, mute, the test sound, Back to HDMI,
  the Display modes, a preference at start, and a new HDMI output while Luna runs. Screens go to `/shots`. Settings row 6
  (Audio) is `Tab` then seven `Down`; row 7 (Display) is one more `Down`.
- Item 16 (overlay over the stream): `SHOT_FAKE=1 LUNA_DEBUG_OVERLAY=2 FAKE_STREAM_SECONDS=30 SHOT_WAIT=4 scripts/shot.sh en /shots/overlay-en.png Down Return Down Return`
  (and `pt_BR`) starts a stream of Desktop; the overlay opens 2 s into it, over the fake stream window (a fullscreen xterm).

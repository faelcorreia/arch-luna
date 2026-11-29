# Luna scripts

- `dev-container.sh '<command>'`: runs the command in an `archlinux:latest` container with the repo mounted at `/repo/luna`,
  Xvfb on `:99` (or `LUNA_DISPLAY_NUM`, e.g. `98` when another agent uses `:99`; the Xvfb is inside the container) and
  openbox running. It exports `LUNA_DEV_CONTAINER=1` to the command (item 64). Cargo cache in `$MOON_ISO_DATA/cargo`,
  build target in `$MOON_ISO_DATA/luna-target`, screenshots in `$MOON_ISO_DATA/luna-shots`
  (default `/mnt/Data/Apps/moonlight-iso`). Ex.: `luna/scripts/dev-container.sh 'cargo test && cargo build --release'`.
- `shot.sh <pt_BR|en> <file.png> [key ...]`: starts `luna` on X with `renderer = "software"`, temporary config and HOME,
  presses the xdotool keys given (`Down`, `Return`, `Escape`...), waits and saves the screen with `xwd` + `magick`.
  `SHOT_FAKE=1` runs `fake-moonlight` with a test `Moonlight.conf`; `FAKE_*` variables drive the fake (see its header).
  The apps of the fake paired host ("Gaming PC", 127.0.0.1) come from the dev server `fake-applist.sh` (below), so the
  Home shows them after `Down Return` on the host card. Runs inside the container:
  `luna/scripts/dev-container.sh 'scripts/shot.sh pt_BR /shots/pt_BR.png'`. Item 45 capture of the Home with apps:
  `LUNA_DISPLAY_NUM=98 luna/scripts/dev-container.sh 'SHOT_FAKE=1 SHOT_WAIT=8 scripts/shot.sh en /shots/home-apps.png Down Return'`
  (Gaming PC is the first card; the apps of it are the row under the card). `FAKE_HOST_ONLINE=1` (with `SHOT_FAKE=1`)
  starts the stub `GET /serverinfo` of `fake-applist.sh` on 127.0.0.1:47989, so Gaming PC's card says **Online**
  instead of Offline. Item 55 (the README screenshot `assets/luna-home.png`), run from the repo root:
  `LUNA_DISPLAY_NUM=91 luna/scripts/dev-container.sh 'dbus-run-session -- bash -c "SHOT_FAKE=1 FAKE_HOST_ONLINE=1 SHOT_NET=fake FAKE_NM_ONLINE=1 SHOT_WAIT=8 scripts/shot.sh en /shots/luna-home.png"'`
  (no keys: the first paired online host is chosen at start and its apps load alone, so the focus ring stays on
  Gaming PC and no app tile gets one)
  then, on the host, `magick "${MOON_ISO_DATA:-/mnt/Data/Apps/moonlight-iso}/luna-shots/luna-home.png" -strip -define png:compression-level=9 assets/luna-home.png`
  (the file is already under 100 KB; `-strip` and compression level 9 keep every pixel).
- `fake-applist.sh` (sourced by `shot.sh` and `flow-check.sh`): `fake_applist_start <conf> <dir>` runs
  `cargo test serve_applist_for_screenshots -- --ignored` in the background. That dev server (an ignored test in
  `luna/src/adapters/applist/tests.rs`, not a real test) listens on `127.0.0.1:47984`, the HTTPS port of the apps request,
  asks the client certificate of its own identity and answers `fixtures/screenshot_applist.xml` ("Desktop" first, then
  Steam, Doom, Retro Arch, a long name, Media). It writes `Moonlight.conf` to `FAKE_APPLIST_CONF` (through a `.tmp`
  file) with the identity and the pinned srvcert of Gaming PC; Living room and Unpaired box are as `write-conf` writes
  them. It stops when `FAKE_APPLIST_STOP` exists (`fake_applist_stop` touches it) or after `FAKE_APPLIST_SECONDS`
  (default 600). The certificates are made by rcgen on each start, so nothing of a real Sunshine is used, and the
  port must be free in the container (the start fails with the test's log otherwise). The apps of the fake come from
  this server; the `list` command of `fake-moonlight` was removed (no caller since item 43). `fake_serverinfo_start`
  (used by `shot.sh` with `FAKE_HOST_ONLINE=1`) compiles a tiny C stub and listens on 127.0.0.1:47989, the online
  check port: it answers `HTTP/1.0 200` to every request, so Gaming PC (127.0.0.1) is Online with no real Sunshine.
  `fake_serverinfo_stop` kills it; the stub and its source stay in the shot's temporary folder.
  `SHOT_SCALE=150` sets the text size of the preferences (100, 125 or 150; default 100). System screen (Settings row 8,
  item 29): `Tab Down Down Down Down Down Down Down Down Down Return`; Up and Down scroll its facts, Return saves the report
  (`diag.txt` on the boot stick; the container has none, so the screen says "No boot stick to save to"). Without `vainfo` the decode is unknown; the warning shows
  when every codec is known not to decode (`pacman -S libva-utils` in the container, with no VA-API driver).
  `SHOT_NET_TIMEOUT=10` turns on the boot Wi-Fi check (`network_timeout_s`; the default 0 keeps it off, so Home is
  shown). `SHOT_NET=fake` runs the fake NetworkManager (`cargo test serve_for_screenshots -- --ignored`) on the session
  bus and points Luna's system bus at it; it needs the call under `dbus-run-session`, and `FAKE_NM_ONLINE=1` starts it
  connected to "Casa 5G". Wi-Fi screen: `Tab Down Down Down Return` opens it from Settings; `Return` on a secured
  network opens the password keyboard. Network screen: `Tab Down Down Down Down Return` (details); `Return` on Configure IP,
  `Down Return` on Manual IP, then `Return` on the form opens the Manual IP form; `Down Return` on the details is the
  connection test. With `SHOT_NET=fake FAKE_NM_ONLINE=1` the link is "Casa 5G" (DHCP, gateway 192.168.0.1). Example:
  `luna/scripts/dev-container.sh 'dbus-run-session -- bash -c "SHOT_NET=fake SHOT_NET_TIMEOUT=10 SHOT_WAIT=8 scripts/shot.sh en /shots/boot.png"'`.
- `flow-check.sh`: with `fake-moonlight` and the apps of Gaming PC from `fake-applist.sh` (Desktop is streamed), checks that the window is minimized during a stream and comes back focused and
  fullscreen with the app played, and that pairing writes `srvcert`. The stream hint (item 53, item 65) is up over the
  stream while the stream keeps the focus and `_NET_WM_STATE_FULLSCREEN`, and it is gone when the stream ends. Its config
  has `network_timeout_s = 0`, so the boot Wi-Fi screen does not cover Home. It only runs inside `dev-container.sh`
  (item 64): without the `LUNA_DEV_CONTAINER=1` marker it exports, or when the X server on `$DISPLAY` is not Xvfb (the
  display's socket in `/tmp/.X11-unix` belongs to an `Xvfb` process), it exits 1 at once with the message to use
  `dev-container.sh` — so no window opens on the host's screen. Item 16 (overlay): `LUNA_DEBUG_OVERLAY` opens the overlay
  in the stream; the checks are that Luna is on top with the focus (`_NET_CLIENT_LIST_STACKING`, `getactivewindow`), Back
  to game hides it and gives the stream the focus, End stream closes the stream window without `moonlight quit`, Quit
  game calls `moonlight quit`, and a stream that ends with the overlay up leaves Luna focused. Pairing: a pairing past
  `pair_timeout_s` is killed, and B then yes cancels one. Exits 1 on the first failure. Inside the container:
  `luna/scripts/dev-container.sh 'scripts/flow-check.sh'`.
- Item 14 (known controllers, item 61): `SHOT_BT=fake` shows Home with the "No controller" banner; add `FAKE_BT_APPEAR=1`
  to bring a controller into range, which stays unpaired (no notice). Settings row 5 is `Tab Down Down Down Down Down Down`.
- Item 30 (toasts): `SHOT_FAKE=1 SHOT_TOASTS=1 scripts/shot.sh pt_BR /shots/toasts.png` (and `en`) draws three toasts over
  Home (the demo knob `LUNA_TOAST_DEMO`); they last 4 s, so the capture is taken soon after start.
- Item 15 (audio and screens): `dev-container.sh 'dbus-run-session -- scripts/audio-check.sh'` starts PipeWire with two null
  sinks (one named as HDMI, one as a headset), installs the `moon-display` of the ISO build, and drives Luna with xdotool:
  the default output, the saved preferences (`prefs.toml` in a temporary HOME), volume, mute, the test sound, Back to HDMI,
  the Display modes, a preference at start, and a new HDMI output while Luna runs. Screens go to `/shots`. Settings row 6
  (Audio) is `Tab` then seven `Down`; row 7 (Display) is one more `Down`.
- Item 16 (overlay over the stream): `SHOT_FAKE=1 LUNA_DEBUG_OVERLAY=2 FAKE_STREAM_SECONDS=30 SHOT_WAIT=4 scripts/shot.sh en /shots/overlay-en.png Down Return Down Return`
  (and `pt_BR`) starts a stream of Desktop; the overlay opens 2 s into it, over the fake stream window (a fullscreen xterm).
- Item 18 (vault): `dev-container.sh 'dbus-run-session -- scripts/vault-check.sh'` is the vault end to end. A fake boot stick
  (`vault-fixture.sh`: a LUNADATA partition found through `MOON_CMDLINE`, `MOON_DEV` and `MOON_SYSFS`, and a `moon-usb` that
  answers with `MOON_USB`) gets a vault from Settings > Save settings (the password typed twice on the virtual keyboard); a
  pairing fires ConfigDirty and the autosave rewrites the file (its mtime changes); `openssl enc -d -aes-256-cbc -pbkdf2
  -iter 600000` opens it (the password on stdin, this test only) and finds the pairing and the preferences; Luna restarts on
  the password screen, a wrong password only shows the error, and the right one restores the text size. Screens go to
  `/shots`. The virtual keyboard's OK is reached by `Down` x4 and `Right` x6 (the bottom row, then OK). Its letters page has no
  digits: the test password is letters only.
- Item 18 screenshots: `SHOT_VAULT=locked scripts/shot.sh <pt_BR|en> <png>` starts with the password screen (the keyboard open;
  `Down Down Down Down Right Right Right Right Right Return` closes it on Cancel, then `Down Down Down Return` opens the Delete
  popup). `SHOT_VAULT=none` is a stick with no file (`Tab Down x10 Return` opens Save settings). `SHOT_LANG_UNSET=1` saves no
  language (the picker shows with no vault; it is in English until a language is chosen). Power off popup: `Tab Tab Down Return`.
- The crypto crates and the `luna` package are built with `opt-level` 2 in dev builds (`Cargo.toml`): the PBKDF2 loop of the
  vault is generic, so a debug build takes seconds per open or save.

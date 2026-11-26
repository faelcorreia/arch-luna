# Luna scripts

- `dev-container.sh '<command>'`: runs the command in an `archlinux:latest` container with the repo mounted at `/repo/luna`,
  Xvfb on `:99` and openbox running. Cargo cache in `$MOON_ISO_DATA/cargo`, build target in
  `$MOON_ISO_DATA/luna-target`, screenshots in `$MOON_ISO_DATA/luna-shots` (default `/mnt/Data/Apps/moonlight-iso`).
  Ex.: `luna/scripts/dev-container.sh 'cargo test && cargo build --release'`.
- `shot.sh <pt_BR|en> <file.png> [key ...]`: starts `luna` on X with `renderer = "software"`, temporary config and HOME,
  presses the xdotool keys given (`Down`, `Return`, `Escape`...), waits and saves the screen with `xwd` + `magick`.
  `SHOT_FAKE=1` runs `fake-moonlight` with a test `Moonlight.conf`; `FAKE_*` variables drive the fake (see its header).
  Runs inside the container: `luna/scripts/dev-container.sh 'scripts/shot.sh pt_BR /shots/pt_BR.png'`.
- `flow-check.sh`: with `fake-moonlight`, checks that the window is minimized during a stream and comes back focused and
  fullscreen with the app played, and that pairing writes `srvcert`. Exits 1 on the first failure. Inside the container:
  `luna/scripts/dev-container.sh 'scripts/flow-check.sh'`.

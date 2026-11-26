# Luna scripts

- `dev-container.sh '<command>'`: runs the command in an `archlinux:latest` container with the repo mounted at `/repo/luna`,
  Xvfb on `:99` and openbox running. Cargo cache in `$MOON_ISO_DATA/cargo`, build target in
  `$MOON_ISO_DATA/luna-target`, screenshots in `$MOON_ISO_DATA/luna-shots` (default `/mnt/Data/Apps/moonlight-iso`).
  Ex.: `luna/scripts/dev-container.sh 'cargo test && cargo build --release'`.
- `shot.sh <pt_BR|en> <file.png>`: starts `luna` on X with `renderer = "software"`, temporary config and HOME,
  waits and saves the screen with `xwd` + `magick`. Runs inside the container:
  `luna/scripts/dev-container.sh 'scripts/shot.sh pt_BR /shots/pt_BR.png'`.

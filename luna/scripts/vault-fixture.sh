#!/usr/bin/env bash
# Fixtures for the vault (item 18), sourced by shot.sh and vault-check.sh; not run on its own. A fake boot stick: a LUNADATA
# partition (sdb1) of the disk the system booted from (`archisodevice=/dev/sdb` on the command line), found through the
# injectable roots MOON_CMDLINE, MOON_DEV and MOON_SYSFS (adapters/vault/locate.rs). The `moon-usb` of the stick is a script
# that answers `up` with MOON_USB (a folder, the stick's content) and does nothing on `down`. The file is
# MOON_USB/moonlight/conf.tar.enc, written by openssl (the same format as the owner's, `openssl enc -aes-256-cbc -pbkdf2`).
# vault_stick <dir>: builds the stick under <dir> and exports the environment (MOON_*, and the config line moon_usb).
# vault_file <dir> <password> <lang>: writes a vault file with a prefs.toml (lang) in it. The password goes on stdin only.

vault_stick() {
  local d="$1"
  mkdir -p "$d/cmd" "$d/dev/disk/by-label" "$d/sys/devices/sdb/sdb1" "$d/sys/class/block" "$d/usb/moonlight" "$d/root/root/.config/luna"
  : > "$d/dev/sdb1"
  : > "$d/sys/devices/sdb/sdb1/partition"
  ln -sfn "$d/sys/devices/sdb" "$d/sys/class/block/sdb"
  ln -sfn "$d/sys/devices/sdb/sdb1" "$d/sys/class/block/sdb1"
  ln -sfn ../../sdb1 "$d/dev/disk/by-label/LUNADATA"
  printf 'archisodevice=/dev/sdb quiet\n' > "$d/cmd/cmdline"
  printf '#!/bin/sh\ncase "$1" in up) echo "$MOON_USB" ;; esac\n' > "$d/moon-usb"
  chmod +x "$d/moon-usb"
  export MOON_CMDLINE="$d/cmd/cmdline" MOON_DEV="$d/dev" MOON_SYSFS="$d/sys" MOON_USB="$d/usb" MOON_ROOT="$d/root"
  VAULT_CONFIG_LINE="moon_usb = \"$d/moon-usb\""
}

vault_file() {
  local d="$1" password="$2" lang="$3"
  printf 'lang = "%s"\ntext_scale = 100\n' "$lang" > "$d/root/root/.config/luna/prefs.toml"
  tar -C "$d/root" -cf "$d/plain.tar" root/.config/luna
  printf '%s' "$password" | openssl enc -aes-256-cbc -pbkdf2 -iter 600000 -md sha256 -salt -pass stdin \
    -in "$d/plain.tar" -out "$d/usb/moonlight/conf.tar.enc"
  rm -f "$d/plain.tar"
}

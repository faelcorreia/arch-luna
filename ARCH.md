# ARCH.md: Luna

Architecture of Luna, the interface that runs in place of plain Moonlight on Arch Luna (`luna/`). Follows
`harness/arch-format.md`. The brake is `tests/test_architecture.py`. Where code and this document disagree, this
document defines what applies.

## Layers

| layer | folder/files | responsibility | forbidden |
|---|---|---|---|
| Core (state, screens, intents) | `luna/src/core/` | UI state, screens, intents (`Action`), rules (pair, play, overlay); pure | I/O, `Command`, `zbus`, `slint`, `std::fs`, `std::process`, `std::net`; importing any other layer |
| Input | `luna/src/input/`: `input/mod.rs` (gilrs thread), `input/pad.rs` (gamepad map), `input/repeat.rs` (direction repeat), `input/hold.rs` (Select+Start hold) | gilrs and keyboard become core actions (`Up/Down/Left/Right/Accept/Back/TabPrev/TabNext/Menu`); Select+Start 2 s detector | `slint`, `zbus`, `Command`; screen state |
| Effects (one module per effect) | `luna/src/effects/`: `mod.rs`, `network.rs`, `bluetooth.rs`, `audio.rs`, `display.rs`, `moonlight.rs`, `vault.rs`, `power.rs`, `diag.rs` | system I/O (NetworkManager, BlueZ, pactl, xrandr, moonlight, vault, logind); receives a request from core and returns an event | `slint`; importing `ui_bridge` or `input`; drawing screens |
| Drawing bridge | `luna/src/ui_bridge.rs` and `luna/ui/*.slint` | the only module that imports `slint`; draws core state, turns screen events into intents, controls the X11 window | system I/O, `Command`, `zbus`, business rules (these belong in core) |
| Config | `luna/src/config.rs` | reads `/etc/luna/config.toml` (or `LUNA_CONFIG`) and `~/.config/luna/prefs.toml`; atomic write of prefs | effects; screen logic; core |
| Process entry | `luna/src/main.rs` | wires the parts (config, core, input, effects, bridge) and runs the loop | business rules; direct I/O |

The drawing layer is the only one that paints the screen. Whoever needs drawing asks it.

## Dependency direction

Allowed, top to bottom: `main.rs` → `ui_bridge`, `input`, `effects`, `config` → `core`. Effects and input import from
core only the request and event types. `config.rs` does not import effects or core: it takes in and returns values.

Forbidden: `core` importing any module outside `core/`; `effects` importing `ui_bridge` or `input`; `input`
importing `effects` or `ui_bridge`; any module importing `main.rs`; `luna/src/` importing `tests/` or the harness
folder. A cycle between different layers is forbidden. A cycle within one layer only with a reason declared in the
file.

Portability: `core`, `input`, `ui_bridge`, `config` and `luna/ui/` must not depend on x86_64 or on the PC boot
chain. Everything platform-specific (xrandr/X11, GPU drivers, Ventoy partition, archiso, PXE) lives behind an
effect owner or in `iso/`, so a future aarch64 target (e.g. Raspberry Pi, `linuxkms` without X11) swaps owners
and build, not the app.

## Single owner per effect

Whoever produces the effect is the owner; everyone else asks it.

| effect | owner | how it is requested |
|---|---|---|
| screen drawing (Slint) | `ui_bridge.rs` | the core emits state; the bridge redraws |
| X11 window (map, top, focus, `_NET_ACTIVE_WINDOW`) | `ui_bridge.rs` | signal from the core via the bridge |
| Moonlight (`list`, `pair`, `stream`, `quit`) | `effects/moonlight.rs` | `Command` (allowlist) |
| Wi-Fi (NetworkManager, `org.freedesktop.NetworkManager`) | `effects/network.rs` | D-Bus (allowlist) |
| Bluetooth (BlueZ, `org.bluez`) | `effects/bluetooth.rs` | D-Bus (allowlist) |
| audio (`pactl -f json`, `wpctl`; absorbs `moon-audio` in slice 15) | `effects/audio.rs` | `Command` (allowlist) |
| screen/HDMI (`moon-display`, `xrandr --query`) | `effects/display.rs` | `Command` (allowlist) |
| vault on the pendrive (`moon-usb up/down`, `conf.tar.enc`) | `effects/vault.rs` | `Command` (allowlist) for `moon-usb`; the file write is its own |
| power off (logind `PowerOff`) | `effects/power.rs` | D-Bus `org.freedesktop.login1` (allowlist) |
| diagnostics (`moon-diag`, slice 19) | `effects/diag.rs` | `Command` (allowlist) |
| config and prefs path formatting | `config.rs` | path function from `LUNA_CONFIG` and HOME |
| prefs persistence (`prefs.toml`) | `config.rs` | atomic write (`.tmp`, then rename) |
| user-facing text (i18n) | `.po` via `@tr` in `luna/ui/*.slint` | no text in Rust; an error is an enum translated in the `.slint` |

Brake rule: `Command::new` only in the owners `moonlight`, `audio`, `display`, `vault` and `diag`; `zbus` only in the
owners `network`, `bluetooth` and `power`; `slint` only in `ui_bridge.rs`. Creating a second place that produces an
effect requires changing the owner first; a copy is allowed only as an exception declared in the file, with the
reason.

## Events

| event | emitter | transport | consumer | owner |
|---|---|---|---|---|
| `ConfigDirty` | `effects/bluetooth.rs`, `effects/network.rs` (connection ok), `effects/audio.rs`, `effects/display.rs` (pref), `effects/moonlight.rs` (paired ok) | channel to the loop in `main.rs` | core marks dirty; `effects/vault.rs` saves (autosave with 3 s debounce, with the password in memory) | `vault.rs` (save) |
| `OverlayRequested` | `input` (Select+Start held for 2000 ms) | channel to the bridge (`ui_bridge.rs`) | core (turns on the overlay window only while a stream runs) | core |
| controller connected/disconnected (count) | `input` (gilrs, hotplug) and `effects/bluetooth.rs` | channel to the bridge (`ui_bridge.rs`) | core (count exposed to the core, policy of slice 14) | core |
| end of stream | `effects/moonlight.rs` (process exited) | channel to `main.rs` | core (returns to the app screen, focused on the app that was played) | core |
| hosts and apps read (`Event::Hosts`, `Event::Apps`: conf, mDNS, `serverinfo`, `moonlight list`) | `effects/moonlight.rs` (fresh read on each request, every 10 s when idle) | channel to the bridge (`ui_bridge.rs`) | core (applies the read; it does not diff); a host chosen asks for its apps | `effects/moonlight.rs` |

Rule: a signal only wakes up; the state comes from re-reading the owner. The consumer does not trust the signal's
payload to decide the state.

## Live state in tmux

Not applicable: Luna does not use tmux. The session is `moon-session` on openbox (see Session lifecycle).

## UI

- Focus, cursor and active are separate things: focus is who receives the action (glow `#3C96FF`); cursor is the
  position on the virtual keyboard; active is the chosen item (tab, host, app).
- Focus is never lost when switching screens.
- Style is a function of state (`estilo(estado)`), not state stored in the widget.
- Colors come from the tokens in `luna/ui/theme.slint`; Lucide icons (ISC) in `luna/ui/icons/`.
- Single app in fullscreen, with no window scheme. The wallpaper is the app's background.

## Session lifecycle

- Boot: `moon-session` starts openbox, runs `moon-display auto` and enters `while :; do luna; sleep 1; done`.
  Until slice 19, the old path (`moon-start`, Meta+P) keeps working.
- With `moonlight/conf.tar.enc` on the pendrive, the password screen comes before network and hosts. With no network
  within 10 s (config), it opens Wi-Fi (skippable) and then Home.
- Stream: the Luna window hides (`run_event_loop_until_quit`) and reappears focused on the app when the `moonlight`
  process ends. The overlay is opaque; the stream keeps running behind it.
- Power off: saves if there is a password in memory, then asks logind for `PowerOff`.

## Agent adapters

Not applicable: Luna has no AI agent at runtime.

## Config and state

| file | format owner | writers |
|---|---|---|
| `/etc/luna/config.toml` (or `LUNA_CONFIG`) | `config.rs` | installed by `iso/build.sh`; read-only at runtime |
| `~/.config/luna/prefs.toml` | `config.rs` | `config.rs` (atomic write) |
| `~/.config/Moonlight Game Streaming Project/Moonlight.conf` (QSettings, `hosts` array; `srvcert` = paired) | `effects/moonlight.rs` (read) | `moonlight` (pairing and hosts); `iso/build.sh` (initial values: `gamepadmouse=false`, `backgroundgamepad=false`) |
| Wi-Fi profiles (`/etc/NetworkManager/system-connections`) | `effects/network.rs` (D-Bus) | NetworkManager |
| BT pairings (`/var/lib/bluetooth`) | `effects/bluetooth.rs` (D-Bus) | BlueZ |
| `moonlight/conf.tar.enc` on the Ventoy partition | `effects/vault.rs` | only `vault.rs` |

Hard requirement of the vault (decided by Rafael on 26/11, epic 4):

- Format identical to `openssl enc -aes-256-cbc -pbkdf2 -iter 600000` (`Salted__` + 8-byte salt, PBKDF2-HMAC-SHA256,
  32 bytes of key + 16 of IV).
- Contents: Wi-Fi (NM), BT pairings (BlueZ), Moonlight hosts and pairing, Luna prefs (language, text,
  audio, screen).
- Plaintext never on the pendrive. Password only in memory (`Zeroizing`), never in argv, env or a file.
- Save: tar of the same paths → `.tmp` → `sync` → copy to `.bak` → `rename`.
- Restore: decrypts in memory and extracts only `etc/NetworkManager/system-connections`,
  `root/.config/Moonlight Game Streaming Project`, `var/lib/bluetooth` and `root/.config/luna`; rejects absolute paths
  and `..`.
- The file must open, and keep opening, on the PC with `openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000`.
- Password asked at boot inside the app (virtual keyboard, with "Skip"). First time creates the password (twice).
- No pendrive (PXE): returns `Unavailable`, without error; the app works without the vault.

## Language and contracts

- Code, identifiers and comments in English (project standard).
- Repo docs (`ARCH.md`, `README.md`) are in English. Declared exception: `BACKLOG.md` stays in pt-BR (agent control,
  harness rule); it is not repo documentation.
- User-facing texts in pt-BR (main) and en, via `@tr` in the `.slint`, `.po` embedded in
  `i18n/pt_BR/LC_MESSAGES/luna.po`. No text originates in Rust.
- External contracts stay as strings and do not change without migration: config keys (`moonlight_bin`,
  `moonlight_conf`, `renderer`, `gamepadmouse`, `backgroundgamepad`), environment variables (`LUNA_CONFIG`, `LUNA_DEBUG_OVERLAY`, `MOON_USB`,
  `MOON_ROOT`, `MOON_ISO_DATA`), format labels (`Salted__`, `srvcert`, `hostname`, `hosts`).

## Known debts

| debt | reason | direction of the fix |
|---|---|---|
| `moon-tui`, `moon-start`, `moon-save`, shortcuts Meta+P, Menu and Ctrl+Alt+M, packages `rofi` and `xterm` in `iso/build.sh` | the old path stays active until Luna takes over the session (slices 8 to 18) | remove in slice 19; no brake (it is shell, outside `luna/src`) |
| `moon-audio` in `iso/build.sh` | absorbed by `effects/audio.rs` | remove in slice 15; no brake (shell) |
| volume and brightness keys and F9 in openbox | second declared owner of volume (the owner is `effects/audio.rs`) | move to Luna with the overlay (slice 16); no brake (openbox) |

## Maintenance

- If a layer, owner, event or debt changes, this file changes in the same commit as the code.
- The migration that closes a debt removes its line here and, if any, its line in the brake's allowlist, in the same
  commit.
- The debt list only shrinks. A new exception requires a new line with reason and direction.
- The brake `python3 -m unittest tests/test_architecture.py -v` fails if this file is missing, a minimum section or
  their order, if a `luna/src/` module is not cited here, if `slint` appears outside `ui_bridge.rs`, if `Command::new`
  or `zbus` appears outside the owners, or if an allowlist owner is not cited here.
- The brake covers only `luna/src/`. Shell (`iso/*.sh`) and openbox are declared in the debt table until the
  corresponding slice.

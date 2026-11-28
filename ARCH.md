# ARCH.md: Luna

Architecture of Luna, the interface that runs in place of plain Moonlight on Arch Luna (`luna/`). Follows
`harness/arch-format.md`. The brake is `tests/test_architecture.py`. Where code and this document disagree, this
document defines what applies.

## Layers

| layer | folder/files | responsibility | forbidden |
|---|---|---|---|
| Core (state, screens, intents) | `luna/src/core/`: `mod.rs` (only composes: the state and `new`), `core/types.rs` (shared: `Action`, `Tab`, `Focus`, `Host`, `App`, `AppsError`, `Event`, the data of the owners), `core/types/request.rs` (`Request`, what the core asks of the owners; split out to keep `types.rs` under the brake), `core/types/system.rs` (the facts of Settings > System, `DiagError` (`NoStick`, `Failed`); the vault's `VaultState` (none, locked, open, unavailable), `VaultWhy`, `VaultError`), `core/system.rs` (System, Settings row 8: the facts, the scroll, Save diagnostics; the resolution and IP are read from the display and network state; tests `core/system/tests.rs`), `core/vault.rs` (the vault: the state the owner reported, `Open` once this session opened or saved it, the last failure, and the reloads asked after an open (`NetReloadConnections`, `BtRestart`); the password of the session (`Secret`, kept after an open, a create or a check), the saves in flight (one at a time, the queued one waits), the autosave (3 s debounce, `config_changed` and `vault_tick`), Power off waiting for its save; the first screen is `core/vault/boot.rs` (`Gate`: waiting, password, language picker, done) and Save settings is `core/vault/save.rs` (`Phase`, `Need`, `SaveError`); tests `core/vault/tests.rs`, `core/vault/flow_tests.rs` (the first screen, autosave, power off) and `core/vault/save_tests.rs` (Save settings)), `core/nav.rs` (tabs, focus, dispatch to the screen; the coordinator; tests `core/nav/tests.rs`), `core/nav/tabs.rs` (the tab bar and the focus on a list: the moves along a list screen, the focus kept on an item that exists, the change of tab; part of the dispatch), domains `core/hosts.rs` (Home: hosts and apps grid), `core/settings.rs` (language, text size), `core/power.rs` (Power tab: "Power off?" first; the confirmed answer goes to `vault.rs`, which saves first when the password is in memory; tests `core/power/tests.rs`), `core/confirm.rs` (the yes-or-no popup: Delete saved settings, Power off; Cancel is the default; tests `core/confirm/tests.rs`), `core/overlay.rs` (overlay during a stream: the menu's items and focus, the pads; tests `core/overlay/tests.rs`), `core/pairing.rs` (PIN screen: wait, paired, failed), `core/support.rs` (item 41: which Moonlight failures, a list that errors or times out, a pairing that fails, a stream that does not start, ask for a support log, `Request::SupportLog` with an English reason; tests `core/support/tests.rs`), `core/stream.rs` (play and return; the stream flag `playing`), `core/keyboard.rs` (virtual keyboard: text, layer, the key in focus; its pages are `core/keyboard/layout.rs`, its tests `core/keyboard/tests.rs`), `core/audio.rs` (Audio, Settings row 6: the outputs, the HDMI profile, volume 0 to 150, mute, the test sound, Back to HDMI, the chosen output as pref; tests `core/audio/tests.rs`), `core/display.rs` (Display, Settings row 7: mirror, extend, one screen, detect again; the mode as pref; tests `core/display/tests.rs`), `core/types/audio.rs` and `core/types/display.rs` (their data), `core/address.rs` (host address check: IPv4, IPv6, name), `core/network.rs` (Wi-Fi: last read of the owner, the Wi-Fi screen at boot or from Settings, its list, connect, forget and the hidden network; tests `core/network/tests.rs`), `core/netconf.rs` (Network screen, Settings row 3: details of the link in use, Configure IP, the Manual IP and Manual DNS forms, the connection test; its checks `core/netconf/form.rs`, tests `core/netconf/tests.rs`), `core/toast.rs` (toasts, item 30: the queue of up to 3 on screen for 4 s each with 8 waiting, the dedupe of 2 s, the mapping of the events to toasts; tests `core/toast/tests.rs`), `core/bluetooth.rs` (Bluetooth, Settings row 4: the list grouped by type, the device screen and its actions, Forget with confirmation, the passkey or confirmation prompt, the owner's results and the connect transitions; tests `core/bluetooth/tests.rs`; its data types are in `core/types/bluetooth.rs`, re-exported by `core/types.rs`; `core/bluetooth/autopair.rs` is the auto-pairing of controllers (item 14: the search on while no gamepad is connected, no stream runs and the setting is on; known controllers connected first; a new controller paired one at a time; the notice; Settings row 5; tests `core/bluetooth/autopair/tests.rs`)) | UI state, screens, intents, rules (pair, play, overlay); pure | I/O, `Command`, `zbus`, `slint`, `std::fs`, `std::process`, `std::net`; importing any other layer; a domain importing another domain (see Dependency direction) |
| Input | `luna/src/input/`: `input/mod.rs` (gilrs thread), `input/pad.rs` (gamepad map), `input/repeat.rs` (direction repeat), `input/hold.rs` (Select+Start hold) | gilrs and keyboard become core actions (`Up/Down/Left/Right/Accept/Back/TabPrev/TabNext/Menu`, and `Space`/`Shift` from X/Y, used by the virtual keyboard; `Submit` is the physical Enter, which the drawing bridge sends: Confirm on the virtual keyboard, Accept elsewhere, item 35); Select+Start 2 s detector | `slint`, `zbus`, `Command`; screen state |
| Adapters (one module per effect) | `luna/src/adapters/`: `mod.rs`, `moonlight.rs` (today: list, pair, stream; the Moonlight owner), `adapters/moonlight/parse.rs` (pure parsing of `Moonlight.conf`, the apps CSV and `serverinfo`), `adapters/moonlight/pair_wait.rs` (waits for `moonlight pair` while the owner's queue stays open: cancel and timeout kill only that child), `adapters/moonlight/stream_wait.rs` (waits for `moonlight stream` the same way; End stream and Quit game send SIGTERM to it, and Quit game then asks `moonlight quit`), `adapters/moonlight/list.rs` (`run_list`: the `moonlight list` child, spawned by `moonlight.rs`, polled against its time limit, its pipes read by threads, its stderr and exit code appended to the Moonlight log), `adapters/moonlight/tests.rs` (the owner's tests, with real children), `adapters/network.rs` (the network owner: loop, `Nm` trait, boot timeout, IPv4 change; `adapters/network/nm.rs` is NetworkManager over zbus, the Wi-Fi calls; `adapters/network/saved.rs` gives a new password to a saved Wi-Fi profile (it goes back to the old one when the network does not come up), `adapters/network/details.rs` reads the connection in use and `adapters/network/ip.rs` sets its IPv4 (`Update` of the profile, then activation), both through the proxies of `adapters/network/proxies.rs`, which holds the zbus proxies of the NM interfaces; `adapters/network/tests.rs` tests the loop with a fake `Nm`; the test fake NM is `adapters/network/fake.rs` with its IP side in `adapters/network/fake/ip.rs`, its D-Bus tests `adapters/network/dbus_tests.rs`), `adapters/audio.rs` (the audio owner: the loop, the `Pulse` trait, the `pactl subscribe` child that wakes it, the test sound; tests `adapters/audio/tests.rs`, test fake `adapters/audio/fake.rs`; `adapters/audio/parse.rs` is the pure parse of `pactl -f json` (fixtures in `adapters/audio/fixtures/`), `adapters/audio/policy.rs` the pure rules of the outputs (tests `adapters/audio/policy/tests.rs`), `adapters/audio/pactl.rs` the real `pactl` calls and the subscription, `adapters/audio/chime.rs` the test sound (`adapters/audio/chime.wav`, made for this project)), `adapters/display.rs` (the screens owner: `xrandr --query` and `moon-display`, the `Screens` trait; tests `adapters/display/tests.rs`; `adapters/display/parse.rs` is the pure parse of `xrandr --query`, fixtures in `adapters/display/fixtures/`), `adapters/diag.rs` (the diagnostics owner: the System facts (kernel, CPU, memory, `lspci -k`, `vainfo`, the boot mode from `/proc/cmdline`, the version file `/etc/luna/version`) and Save diagnostics: the same facts written to `diag.txt` on the boot stick, with the time limits of `timed`; the `Machine` trait, its loop tested with a fake in `adapters/diag/tests.rs`; `adapters/diag/parse.rs` is the pure parse, fixtures in `adapters/diag/fixtures/`; `adapters/diag/report.rs` is the pure text of the report, tested in the same file; `adapters/diag/net.rs` (item 41) reads the network block (`ip -br addr`, `ip route` through `timed`, the hosts of `Moonlight.conf` with TCP 47989 and 47984 and `GET /serverinfo` probes of 1 s each, the tails of `/tmp/moonlight.log` and `/tmp/luna.log`), and `adapters/diag/support.rs` (item 41) writes the support logs: `luna-logs/<AAAAMMDD-HHMMSS>.txt` on the boot stick, at most 20 files (the oldest go first), 256 KiB each, one automatic log per 30 s (`due`); `serve` answers `Request::SupportLog` with no event, and `save_log` is also called by `luna --save-log <reason>` (`main.rs`, the Luna loop's give-up in `iso/build.sh`); tests `adapters/diag/support/tests.rs`), `adapters/timed.rs` (the process runner with a time limit, for the audio, display and diag owners: the only `Command::new` they use), `adapters/netprobe.rs` (the connection test: TCP connects to the gateway, a name resolution and the PC on 47989; tests `adapters/netprobe/tests.rs`), `adapters/bluetooth.rs` (the Bluetooth owner: loop, the `Bluez` trait, searches with their stop, operations on their own threads, the transitions between reads, the reconnection at start; tests `adapters/bluetooth/tests.rs`; the D-Bus side is `adapters/bluetooth/bluez.rs` (the `Dbus` that implements the trait, the parse of `GetManagedObjects`), `adapters/bluetooth/agent.rs` (the pairing agent `org.bluez.Agent1` with `Answers`; a gamepad cannot type, so for a gamepad the agent answers a PIN with `0000` and a passkey with 0 at once, with no prompt, while a keyboard or other device keeps the on-screen code; for the device of an automatic pairing (item 14) it accepts a Just Works or confirmation alone, and never a typed code; it answers a device only while a pairing Luna started for it runs (`Answers::mark_pairing`: the user picked it, or item 14 asked), and refuses any other pairing with no prompt; `bluez.rs` registers the agent again with each BlueZ that owns `org.bluez` (a restart drops it), and after `BtRestart` the owner reads every 2 s for 10 s), `adapters/bluetooth/proxies.rs` (the zbus proxies of BlueZ), `adapters/bluetooth/classify.rs` (pure: device kind, with the gamepad rules of item 14 (class, appearance, icon, and HID/HOGP UUID with a gamepad name), and object paths), the test fake `adapters/bluetooth/fake.rs` with its device objects in `adapters/bluetooth/fake/device.rs`, its D-Bus tests `adapters/bluetooth/dbus_tests.rs`, which include the policy and the owner together over the fake), `adapters/vault.rs` (the vault owner, item 17: `adapters/vault/format.rs` (pure: the openssl format, PBKDF2 600000, AES-256-CBC, `Zeroizing` keys; tests `adapters/vault/tests.rs`), `adapters/vault/archive.rs` (the tar of the four allowed paths; the checked restore in two passes, refusing `..`, absolute paths, devices, hard links and escaping symlinks; tests `adapters/vault/archive/tests.rs`, `adapters/vault/pad_keys.rs` (the two Moonlight keys of the overlay, written again after a restore)), `adapters/vault/locate.rs` (the boot pendrive found by ID: `archisosearchuuid=`/`archisodevice=` or `/dev/mapper/ventoy`, then only the partitions of that disk; tests `adapters/vault/locate/tests.rs`), `adapters/vault/owner.rs` (the thread, the `Vault` trait, the `moon-usb up <partition>` mount with time limits, `.tmp`, `.bak`, rename; `Settings::from_env` reads `MOON_ROOT`, `MOON_CMDLINE`, `MOON_DEV`, `MOON_SYSFS`), the rest of the owners to come: `core/power.rs` | system I/O (NetworkManager, BlueZ, pactl, xrandr, moonlight, vault, logind); receives a request from core and returns an event | `slint`; importing `ui_bridge` or `input`; drawing screens |
| Drawing bridge | `luna/src/ui_bridge/`: `ui_bridge/mod.rs` (window, shell, input wiring, language switch, window minimized while a stream runs), `ui_bridge/home.rs`, `ui_bridge/settings.rs`, `ui_bridge/power.rs` (the Power tab's failure line), `ui_bridge/boot.rs` (the first screen and the vault's state and place), `ui_bridge/save.rs` (Save settings), `ui_bridge/confirm.rs` (the popup), `ui_bridge/pair.rs`, `ui_bridge/network.rs` (header icon, Settings row, Wi-Fi screen), `ui_bridge/netconf.rs` (Network screen, its forms and test lines), `ui_bridge/bluetooth.rs` (the Bluetooth list, device screen and prompt), `ui_bridge/audio.rs` (the Audio rows), `ui_bridge/display.rs` (the Display screens and rows), `ui_bridge/system.rs` (the System screen, Settings row 8), `ui_bridge/toast.rs` (the toasts over the window, the model replaced only when they change), `ui_bridge/overlay.rs` (the overlay menu's focus and whether it is the window's content) (one file per screen; the virtual keyboard is drawn in `ui_bridge/mod.rs`, where the shell is); and `luna/ui/` (see Drawing layout) | the only module tree that imports `slint`; draws core state, turns screen events into intents, controls the X11 window | system I/O, `Command`, `zbus`, business rules (these belong in core) |
| Config | `luna/src/config.rs` | reads `/etc/luna/config.toml` (or `LUNA_CONFIG`) and `~/.config/luna/prefs.toml`; atomic write of prefs | adapters; screen logic; core |
| Process entry | `luna/src/main.rs` (and `luna/src/lib.rs`: the library of the config, core and owners, which `tests/` uses) | wires the parts (config, core, input, adapters, bridge) and runs the loop | business rules; direct I/O |

The drawing layer is the only one that paints the screen. Whoever needs drawing asks it.

Drawing layout (`luna/ui/`): `app.slint` only mounts the screens (`MainWindow`, the keys, the footer); `screens/home.slint`,
`screens/settings.slint`, `screens/power.slint` (one per tab), `screens/pair.slint` (pairing, drawn over the tabs), `screens/system.slint` (System, Settings row 8: the facts, Up and Down scroll, Save diagnostics; drawn over the window until B), `screens/wifi.slint` (Wi-Fi, drawn over the window at boot or from Settings), `screens/netconf.slint` (Network: details, Configure IP, connection test) and `screens/netform.slint` (Manual IP and Manual DNS forms), both over the window from Settings row 3; `screens/bluetooth.slint` (Bluetooth: list, device, Forget question, over the window from Settings row 4) and `screens/passkey.slint` (the passkey or confirmation of a pairing, over everything but the keyboard); `screens/audio.slint` (Audio, over the window from Settings row 6) and `screens/display.slint` (Display, over the window from Settings row 7); `components/toasts.slint` (the toasts, top right under the header, drawn before the screens so they stay under them); `components/` (`header.slint` with logo and tab bar, `rows_view.slint` (a scrolled list whose viewport is a whole number of rows, so no row is cut; used by the Wi-Fi and Bluetooth lists),
`list_row.slint`, `host_card.slint`, `add_host_card.slint`, `app_tile.slint`, `info_line.slint` (a label and value of the details), `keyboard.slint` (the virtual keyboard, shared by every text field); dialogs come in their slices);
`types.slint` (the structs the bridge fills); `theme.slint` (tokens). Identifiers in Slint and Rust are English.

## Dependency direction

Allowed, top to bottom: `main.rs` → `ui_bridge`, `input`, `adapters`, `config` → `core`. Adapters and input import from
core only the request and event types. `config.rs` does not import adapters or core: it takes in and returns values.

Inside `core/`: the domain files (`hosts`, `settings`, `power`, `overlay`, `pairing`, `support`, `stream`, `keyboard`, `address`, `network`, and the domains to come, e.g.
`vault`; `netconf`, `bluetooth`, `audio`, `display` and `toast` are some, each with its forms' or lists' checks in its folder) import only `core/types.rs` and `core/nav.rs`; they do not import each other.
`core/nav.rs` is the coordinator and may call them through `Core` methods; `mod.rs` only composes. The brake enforces the
imports between domains.

Forbidden: `core` importing any module outside `core/`; `adapters` importing `ui_bridge` or `input`; `input`
importing `adapters` or `ui_bridge`; any module importing `main.rs`; `luna/src/` importing `tests/` or the harness
folder. A cycle between different layers is forbidden. A cycle within one layer only with a reason declared in the
file.

Portability: `core`, `input`, `ui_bridge`, `config` and `luna/ui/` must not depend on x86_64 or on the PC boot
chain. Everything platform-specific (xrandr/X11, GPU drivers, Ventoy partition, archiso, PXE) lives behind an
adapter owner or in `iso/`, so a future aarch64 target (e.g. Raspberry Pi, `linuxkms` without X11) swaps owners
and build, not the app.

## Single owner per effect

Whoever produces the effect is the owner; everyone else asks it.

| effect | owner | how it is requested |
|---|---|---|
| screen drawing (Slint) | `ui_bridge/mod.rs` (and the screen files `ui_bridge/home.rs`, `ui_bridge/settings.rs`, `ui_bridge/power.rs`, `ui_bridge/toast.rs`) | the core emits state; the bridge redraws |
| X11 window (map, top, focus, `_NET_ACTIVE_WINDOW`) | `ui_bridge/mod.rs` | signal from the core via the bridge |
| Moonlight (`list`, `pair --pin N`, `stream`, `quit`, SIGTERM of the stream for End stream and Quit game) | `adapters/moonlight.rs` (`moonlight/stream_wait.rs`) | `Command` (allowlist: `moonlight` and `kill -TERM` of its own child) |
| Wi-Fi and IPv4 of the connection in use (NetworkManager, `org.freedesktop.NetworkManager`) | `adapters/network.rs` (D-Bus in `adapters/network/nm.rs`, `details.rs`, `ip.rs`) | `Request::RefreshNetwork`, `WifiScan`, `WifiConnect`, `WifiForget`, `NetApply` (D-Bus allowlist) |
| connection test (gateway, DNS, the PC on TCP 47989; TCP connect only, no ICMP) | `adapters/netprobe.rs` | `Request::NetProbe` (the Internet line is NetworkManager's connectivity, read by the owner, not a probe) |
| Bluetooth (BlueZ, `org.bluez`; powers the adapter at start, which `moon-session` no longer does) | `adapters/bluetooth.rs` (D-Bus in `adapters/bluetooth/bluez.rs`, `agent.rs`, `proxies.rs`) | `Request::BtRefresh`, `BtScan`, `BtAutoScan` (the auto-pairing search, on until asked off), `BtConnect`, `BtDisconnect`, `BtPair`, `BtAutoPair` (a controller the search found), `BtForget`, `BtReply`, `BtCancelPair` (D-Bus allowlist) |
| output of a connected headset (Bluetooth audio) | `adapters/audio.rs` (`audio/policy.rs`: the Bluetooth override, given up when its sink does not show up in 30 s or goes away) | `Request::PreferAudioSink { address }` (emitted by the core on the audio connect transition; a switch for now, not the preference) |
| audio: outputs, HDMI profile, volume, mute, test sound (`pactl -f json`, `pactl subscribe`, `pw-play` or `paplay`; absorbs `moon-audio`) | `adapters/audio.rs` (`audio/pactl.rs`, `audio/policy.rs`, `audio/chime.rs`) | `Request::AudioRefresh`, `AudioSetSink`, `AudioSetProfile`, `AudioSetVolume`, `AudioSetMute`, `AudioTestSound` (commands through `adapters/timed.rs`) |
| System facts (kernel, CPU, memory, GPUs and drivers, VA-API decode per codec, boot mode, version), and the diagnostics report (Save diagnostics: `diag.txt` on the boot stick) | `adapters/diag.rs` (`diag/parse.rs`, `diag/report.rs`) | `Request::SystemRefresh`, `Request::GenerateDiagnostics` (commands through `adapters/timed.rs`: `lspci -k`, `vainfo`; the write through the vault owner) |
| screens: mode and outputs (`moon-display`, `xrandr --query`) | `adapters/display.rs` (`display/parse.rs`) | `Request::DisplayRefresh`, `DisplayApply` (commands through `adapters/timed.rs`) |
| process runner with a time limit (audio, display, diag and vault) | `adapters/timed.rs` (the child leads its own process group, and a timeout kills the group: what `moon-usb` started dies with it), the only `Command::new` of those owners | called by `adapters/audio.rs`, `adapters/display.rs` and `adapters/diag.rs` |
| vault on the pendrive (`moon-usb up <partition>` / `down`, `conf.tar.enc`) | `adapters/vault/owner.rs` (one mount at a time: a static lock, shared with the report below) | `Command` (allowlist) for `moon-usb`, through `timed`; the file write is its own. A first save (`create`) is refused when the file is there; a check decrypts and reads the archive, not only the padding |
| power off (logind `PowerOff`) | `adapters/power.rs` | D-Bus `org.freedesktop.login1` (allowlist); a refusal comes back as `Event::PowerFailed` (a toast) |
| support logs on the boot stick (`luna-logs/`, item 41): a Moonlight failure (`Request::SupportLog`, sent by the core on `Event::Apps` errors, `PairResult` without `paired`, `PairTimedOut` and `StreamEnded { started: false }`) or `luna --save-log <reason>` from the Luna loop's give-up | `adapters/diag.rs` (`diag/support.rs`, `diag/net.rs`); the mount through `vault::owner::with_stick` (the locator's partition, never a scan; no stick: nothing is written, nothing blocks) | `Request::SupportLog { reason }` (no answer); the give-up is a shell call to `luna --save-log`, the one declared exception: the loop writes no file itself |
| the diagnostics report on the boot stick (`diag.txt`: the mount and the unmount) | `adapters/vault/owner.rs` (`save_file`, called by `adapters/diag.rs`; the partition is the locator's, never a scan) | `Command` (allowlist) for `moon-usb`, through `timed`; the file write is its own |
| config and prefs path formatting | `config.rs` | path function from `LUNA_CONFIG` and HOME |
| prefs persistence (`prefs.toml`) | `config.rs` | atomic write (`.tmp`, then rename) |
| user-facing text (i18n) | `.po` via `@tr` in `luna/ui/*.slint` | no text in Rust; an error is an enum translated in the `.slint` |

Brake rule: `Command::new` only in the owners `moonlight`, `timed` (the runner of audio, display and diag), `vault` (`adapters/vault/owner.rs`) and `diag`; `zbus` only in the
owners `network` (`network/nm.rs`, `network/proxies.rs`, and the test files `network/fake.rs`, `network/fake/ip.rs`, `network/dbus_tests.rs`), `bluetooth` (`bluetooth/bluez.rs`, `bluetooth/agent.rs`, `bluetooth/proxies.rs`, and the test files `bluetooth/fake.rs`, `bluetooth/fake/device.rs`, `bluetooth/dbus_tests.rs`) and `power`; `slint` only in the drawing bridge (`ui_bridge/`). `network/details.rs` and `network/ip.rs` make their D-Bus calls through the proxies, so they do not name zbus. Creating a second place that
produces an effect requires changing the owner first; a copy is allowed only as an exception declared in the file, with
the reason.

## Events

| event | emitter | transport | consumer | owner |
|---|---|---|---|---|
| `ConfigDirty` | `adapters/bluetooth.rs` (successful pairing), `adapters/network.rs` (connection ok, IPv4 changed), `adapters/audio.rs`, `adapters/display.rs` (pref), `adapters/moonlight.rs` (paired ok) | channel to the loop in `main.rs` | core marks dirty (`core/vault.rs`, `config_changed`: autosave with a 3 s debounce, one save at a time, only with the password in memory) | `vault.rs` (save) |
| `OverlayRequested` | `input` (Select+Start held for 2000 ms; with `LUNA_DEBUG_OVERLAY=<s>` the bridge sends it `s` seconds into a stream, once: test hook) | channel to the bridge (`ui_bridge/mod.rs`) | core (opens the overlay menu only while a stream runs); the bridge raises the window (`ui_bridge/overlay.rs`) | core |
| controller connected/disconnected: the count (`InputEvent::Pads`) and the change with its name and charge (`InputEvent::Pad`, item 30) | `input` (gilrs, hotplug; a controller over Bluetooth is a gamepad too) | channel to the bridge (`ui_bridge/mod.rs`) | core (count for the auto-pairing policy of slice 14; the change becomes a controller toast) | core |
| end of stream (`Event::StreamEnded`, `started` false if the process could not start) | `adapters/moonlight.rs` (process exited) | channel to the bridge (`ui_bridge/mod.rs`) | core (returns to the app screen, focused on the app that was played; the bridge shows the window again) | core |
| PIN made for a pairing and its result (`Event::PairPin`, `Event::PairResult`, `Event::PairTimedOut`) | `adapters/moonlight.rs` (pair job) | channel to the bridge (`ui_bridge/mod.rs`) | core (pairing screen: PIN, then paired, failed or timed out) | core |
| cancel of a pairing (`Request::CancelPair`, the user confirms B then A) | core (`core/pairing.rs`) | channel to the owner (`adapters/moonlight.rs`) | owner kills its `moonlight pair` child and sends no result (no `PairResult`, no `ConfigDirty`); core already went to Home | `adapters/moonlight.rs` |
| IPv4 change end (`Event::NetApplied { ok }`, then `Event::ConfigDirty` on success, then the read) | `adapters/network.rs` (after `Request::NetApply`: the profile is saved and activated again) | channel to the bridge (`ui_bridge/mod.rs`) | core (Network screen: applied goes to the details; refused stays on the form, marked) | `adapters/network.rs` |
| connection test result (`Event::NetProbes { gateway, dns, host }`) | `adapters/netprobe.rs` (after `Request::NetProbe`) | channel to the bridge (`ui_bridge/mod.rs`) | core (test lines: gateway, DNS, Internet from the last read, PC) | `adapters/netprobe.rs` |
| Wi-Fi read (`Event::Network`: connectivity, Wi-Fi list, network in use, connection in use) | `adapters/network.rs` (first read at start, after each request, and on each NetworkManager signal, which sends `RefreshNetwork` from `network/nm.rs`) | channel to the bridge (`ui_bridge/mod.rs`) | core (applies the read; the boot check reads the last one) | `adapters/network.rs` |
| Wi-Fi connect end (`Event::WifiResult { ssid, connected }`, then `Event::ConfigDirty` on success) | `adapters/network.rs` (connect job) | channel to the bridge (`ui_bridge/mod.rs`) | core (status of the Wi-Fi screen; a connected boot screen goes home) | `adapters/network.rs` |
| no link after the boot wait (`Event::BootNetworkTimeout`, `network_timeout_s`) | `adapters/network.rs` (timer after start, once) | channel to the bridge (`ui_bridge/mod.rs`) | core (opens the boot Wi-Fi screen only if its last read has no link and the screen was not skipped) | `adapters/network.rs` |
| Bluetooth read (`Event::Bluetooth(BtSnapshot)`: adapter, devices; after each request, on each search tick (every 2 s while a search runs), after each operation) | `adapters/bluetooth.rs` | channel to the bridge (`ui_bridge/mod.rs`) | core (applies the read; the list is built from it) | `adapters/bluetooth.rs` |
| Bluetooth connect/disconnect transition (`Event::BtConnection { address, name, kind, connected }`; from the diff of two reads, none on the first read) | `adapters/bluetooth.rs` (`publish`, `transitions`) | channel to the bridge (`ui_bridge/mod.rs`) | core (keeps the last one as `Transition`; a device that is not a controller becomes a toast, `toast.rs`; an audio device connecting asks `Request::PreferAudioSink`) | `adapters/bluetooth.rs` |
| settings saved (`Event::SettingsSaved`, after a successful `Request::VaultSave`) | `adapters/vault/owner.rs` | channel to the bridge (`ui_bridge/mod.rs`) | core (a "Settings saved" toast, `toast.rs`) | the vault |
| power off refused (`Event::PowerFailed`, when logind refuses `PowerOff` or cannot be reached) | `adapters/power.rs` | channel to the loop in `main.rs` | core (a "Could not power off" toast; the Power tab and the popup keep the save's failure, if any) | `adapters/power.rs` |
| Bluetooth operation result (`Event::BtOpResult { address, op, ok }`, then `ConfigDirty` on a successful pairing) and passkey prompt (`Event::BtPrompt { address, code, confirm }`) | `adapters/bluetooth.rs` (jobs), `adapters/bluetooth/agent.rs` (prompt from BlueZ's agent: a code to show, a confirmation, or a PIN/passkey Luna makes and the user types; those wait for `Request::BtReply`, for the pairing time, and no answer is a rejection) | channel to the bridge (`ui_bridge/mod.rs`) | core (device screen: busy and failed; prompt: A yes / B no for a confirmation, B cancels a passkey) | `adapters/bluetooth.rs` |
| hosts and apps read (`Event::Hosts`, `Event::Apps`: conf, mDNS, `serverinfo`, `moonlight list`) | `adapters/moonlight.rs` (fresh read on each request, every 10 s when idle) | channel to the bridge (`ui_bridge/mod.rs`) | core (applies the read; it does not diff); a host chosen asks for its apps | `adapters/moonlight.rs` |
| audio read (`Event::Audio(AudioSnapshot)`: outputs, default, volume, mute, HDMI profiles; after each request, on each `pactl subscribe` line and each 3 s tick) | `adapters/audio.rs` | channel to the bridge (`ui_bridge/mod.rs`) | core (applies the read: the Audio rows and the Settings row) | `adapters/audio.rs` |
| audio request result (`Event::AudioResult { ok }`; a chosen output that worked is followed by `Event::ConfigDirty`) | `adapters/audio.rs` | channel to the bridge (`ui_bridge/mod.rs`) | core (the failure line of the Audio screen; the test sound's result too) | `adapters/audio.rs` |
| System facts (`Event::System(SystemInfo)`, after `Request::SystemRefresh`) and the diagnostics result (`Event::Diagnostics`, after `Request::GenerateDiagnostics`) | `adapters/diag.rs` | channel to the loop in `main.rs` | core (Settings row 8) |
| screens read (`Event::Display(DisplaySnapshot)`: the outputs, after each request and at start) and mode result (`Event::DisplayResult { ok }`; a mode that worked is followed by `Event::ConfigDirty`) | `adapters/display.rs` | channel to the bridge (`ui_bridge/mod.rs`) | core (the Display screen) | `adapters/display.rs` |

Toasts (item 30) have no event of their own: `toast.rs` reads the network read (`Event::Network`), the audio read (`Event::Audio`) and the Bluetooth transition, and keeps its own baselines (the first read sets them without a toast). A controller's toast comes from the input layer only, so a controller over Bluetooth gives one toast, not two.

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
- Size brake: a `.rs` or `.slint` file under `luna/` with more than 400 lines fails, unless its first line is
  `// arch: size-exception <reason>`.

## Session lifecycle

- Splash (item 34): Plymouth theme `luna` (`assets/plymouth/luna/`, script plugin) shows the logo from the initramfs
  (`plymouth` hook) to tty1. Its bar and percentage come from the copy to RAM only: the archiso hook calls `pv`, which
  is `iso/build.sh`'s `dd` copy that sends `plymouth system-update --progress=N`. Plymouth's own quit at multi-user is
  off and getty does not wait for it; `/root/.bash_profile` runs `plymouth quit --retain-splash` before `startx`.
- Boot: `moon-session` starts openbox, runs `moon-display auto` and enters `while :; do luna; sleep 1; done`.
  The tty1 autologin (`iso/build.sh`) runs `startx /usr/local/bin/moon-session -- vt1 -keeptty -nolisten tcp` from
  `/root/.bash_profile` with `exec`: no prompt on the TTY, and when the session ends the login ends too. `DontVTSwitch`
  is set in `xorg.conf.d`, so Ctrl+Alt+F* does not leave Luna.
- The first screen comes before everything else (item 18; blank until the stick answers `vault_start`; after `BOOT_WAIT`, 30 s on the core's clock, or when the first read fails (or the vault thread does not start), the boot goes on without the saved settings and a "Saved settings were not read" toast says so): with `moonlight/conf.tar.enc` on the stick it is the password screen, with the keyboard open at once (its rows: password, language, Continue without saved settings, Delete saved settings with a popup); with no file, or no storage, or after continuing without it, the language picker comes when no language is saved. Then network and hosts. With no network
  within `network_timeout_s` (config, 10 s; 0 turns it off), it opens Wi-Fi (B skips it to Home, and it does not come
  back) and then Home. A link that comes up while it is open goes to Home, and so does a connect that succeeds there.
  From Settings (the "Wi-Fi" row) the same screen opens, and B goes back to the row. The "Network" row (item 3) opens the
  Network screen the same way: details of the connection in use, Configure IP (automatic, manual IP, manual DNS), and
  Test connection; the IP change is saved to the profile and the connection is activated again.
- Pair: Accept on an unpaired host opens the PIN screen. The owner makes a 4-digit PIN and runs `moonlight pair <host>
  --pin N`; the Moonlight window opens over Luna. When it exits, `srvcert` is read again: paired (ConfigDirty) or failed. While it waits, B asks "Cancel pairing?": A kills
  that `moonlight pair` child only and returns to Home (no result); B keeps waiting. After `pair_timeout_s` (config, default
  120 s, counted from the spawn) the child is killed and the screen says the PC did not respond. Other requests that arrive
  meanwhile are kept in the owner's queue and served after the pairing.
- Stream: the Luna window is minimized (the bridge; the loop is `run_event_loop_until_quit`, so it runs until quit) and
  restored, focused on the app, when the `moonlight` process ends. Minimized, not unmapped: on X11 an unmapped window came back
  at its old size with the fullscreen flag kept, and a minimized one keeps both. While the stream runs and the overlay is
  down, the core takes no controls (Moonlight has them). Moonlight's output goes to `/tmp/moonlight.log`.
- Overlay (item 16): Select+Start held 2 s during a stream (`OverlayRequested`, the hold detector of `input/hold.rs`;
  Select+Start+LB+RB is still the native Moonlight quit and never opens it) makes the core's overlay flag true. The bridge
  restores the window (`set_minimized(false)`): the window manager maps it on top and gives it the focus (checked with
  `_NET_CLIENT_LIST_STACKING` and `getactivewindow` in `flow-check.sh`; no `_NET_ACTIVE_WINDOW` call was needed). The menu is
  opaque and covers the window: Back to game (closes it: the window is minimized again and Moonlight gets the focus back, the
  stream goes on), Audio, Display and Bluetooth (the Settings screens, opened from the menu; B returns to the menu), End
  stream (the owner sends SIGTERM to the local `moonlight stream`, the game keeps running on the PC; the overlay stays up
  until the stream ends), Quit game on the PC (the same SIGTERM, then `moonlight quit <host>`), Power off (the Power tab's
  intent). B on the menu is Back to game. Toasts show over the menu (they come after it). When the stream ends (by any
  way) the overlay and the screens opened from it close, and Luna is on the apps, focused.
  The game does not get the pad while Luna is on top: `iso/build.sh` writes `backgroundgamepad=false` (and
  `gamepadmouse=false`) into `Moonlight.conf` (checked in item 16; Moonlight then ignores the pad without focus, and SDL
  does not grab it, so Luna reads it in parallel).
- Test hook `LUNA_DEBUG_OVERLAY=<seconds>` (environment, read in `main.rs`): the bridge sends `OverlayRequested` that many
  seconds into a stream, once per run. It stands for the 2 s hold in `flow-check.sh` and `scripts/shot.sh`
  (`SHOT_FAKE=1 LUNA_DEBUG_OVERLAY=2 FAKE_STREAM_SECONDS=30 scripts/shot.sh en /shots/overlay.png Down Return Down Return`).
  The fake stream (`fake-moonlight stream`) is a fullscreen xterm titled "Fake stream" with DISPLAY set, until SIGTERM.
- Toasts (item 30): the core keeps a queue of at most 3 on screen, 4 s each (counted from when a toast gets its slot); a 4th waits (at most 8 wait, the rest are dropped). The same event (kind and name) within 2 s is dropped. Sources: controller connected or disconnected (battery when the input layer knows it), a Bluetooth device that is not a controller, the audio output that becomes the default ("Sound now on"), the network up or lost, and settings saved (item 17). Top right, under the header, drawn over the screen but under the modal screens (pairing, Wi-Fi, Bluetooth, Audio, Display, passkey, keyboard); they never take focus or input. While the Luna window is hidden behind a stream a toast is dropped, not queued (`luna_hidden`); with the overlay up (item 16) the toasts show normally. Nothing is ever shown on Moonlight's window, so focus never moves to Luna for a toast. The screenshot knob `LUNA_TOAST_DEMO` (set by `scripts/shot.sh` with `SHOT_TOASTS=1`) puts three toasts at start.
- Auto-pairing of controllers (item 14, Settings row 5, default on, pref `auto_pad`): with no gamepad connected (`pads`, from gilrs), no stream running and an adapter, the core asks `BtAutoScan(true)` (the search stays on; the owner re-reads each 2 s), connects the paired controllers first, and pairs each new controller (`BtAutoPair`); a controller whose pairing was asked is asked again only after a 15 s cooldown (`RETRY_COOLDOWN`, timed on the core's clock, set by the bridge). Home shows the "No controller" banner while it is on; a controller that pairs shows its connection as a toast (item 30 replaced the item-14 notice). A gamepad count above zero, or a stream, stops the search; zero again resumes it. Only controllers (classify) are paired; headsets and keyboards are not.
- Bluetooth: Settings row 4 opens the list (grouped by type: controllers, audio, keyboard and mouse, other; connected, then paired, then new by signal; unnamed new devices only with "Show devices without a name"). Search runs for 30 s (the owner stops it). A device: Connect or Disconnect, Forget (with confirmation), or Pair for a new one (Pair, Trust, Connect, with `bt_pair_timeout_s`). A passkey or a confirmation of a pairing is drawn over the window until answered. No adapter: "No Bluetooth adapter", nothing else. At start Luna powers the adapter and connects the paired and trusted devices that are not connected (one job, `bt_connect_timeout_s` each).
- Power off: "Power off?" with A/B (Cancel is the default; the Power tab and the overlay menu ask the same). Then it saves if there is a password in memory, and asks logind for `PowerOff` (`adapters/power.rs`). When that save failed, the popup says the computer did not shut down and its yes is "Power off without saving" (the stick keeps its last good file; Save settings can try again).
- Support logs (item 41): a Moonlight failure (a host list that errors or times out, a pairing that does not succeed, a stream that does not start) makes the core ask the diagnostics owner for `luna-logs/<stamp>.txt` on the boot stick (the same stick and mount as the vault and the report). The file has the time, the reason, the version, the report's facts, the network block (`ip -br addr`, `ip route`, each host of `Moonlight.conf` with its probes) and the tails of both logs (300 lines, 96 KiB each); at most 20 files and 256 KiB each, one automatic write per 30 s. With no stick (PXE) nothing is written and nothing waits. When the Luna loop gives up (5 fast exits), `iso/build.sh` runs `luna --save-log` first. "Save diagnostics" (Settings row 8) writes the same network block and logs into `diag.txt`.
- System (item 29, Settings row 8): read only, except Save diagnostics. It shows the version (`/etc/luna/version`, written at the ISO build from the date and the short commit), kernel, CPU, RAM, the GPUs with the kernel driver (`lspci -k`), decode per codec (`vainfo`: no program is unknown, a failed run is no; with no codec in hardware the screen warns that Moonlight falls back to software decoding), resolution and IP from the owners' last reads, the boot mode (Ventoy USB when `/dev/mapper/ventoy` exists, PXE from `archiso_http_srv=`, `archiso_nfs_srv=` or `archiso_nbd_srv=` on the command line, else unknown; LUNADATA is added by items 27 and 17, which define that partition) and the vault (`none` until items 17 and 18). Save diagnostics writes `diag.txt` (the same facts as the screen, in English) at the root of the boot stick, through the vault's mount (`moon-usb up <partition>`, `moon-usb down`). The stick is the one the locator finds (Ventoy or LUNADATA), never a scan; with no stick (PXE, or none found) the screen says so and nothing is written, and no copy goes to `/tmp`.
- Audio and screens (item 15, Settings rows 6 and 7): `moon-audio` is gone; `adapters/audio.rs` does its work. Each new sink is unmuted at 100%; a new HDMI output becomes the default unless an output was chosen; a card with no profile on gets its HDMI profile; the chosen output (pref `audio_sink`) is the default whenever it is there. A Bluetooth headset that connects (`PreferAudioSink`) takes the output until it goes away, and "Back to HDMI" returns to HDMI. The test sound plays `adapters/audio/chime.wav` on the default output. At start Luna applies the mode of the preference (`display_mode`, `display_output`) with `moon-display`, unless it is auto (the boot already ran `moon-display auto`).

## Agent adapters

Not applicable: Luna has no AI agent at runtime.

## Config and state

| file | format owner | writers |
|---|---|---|
| `luna-logs/<AAAAMMDD-HHMMSS>.txt` at the root of the boot stick (Ventoy or LUNADATA; the reports and the network block, no secret: no password, PIN or certificate) | `adapters/diag/support.rs` (through `vault::owner::with_stick`) | only the diagnostics owner, in `serve` and `save_log` |
| `/etc/luna/config.toml` (or `LUNA_CONFIG`; keys include `bt_pair_timeout_s` and `bt_connect_timeout_s`, item 13, `moon_display`, item 15, and `moon_usb`, item 13 and 19 (the `moon_diag` key left with `moon-diag`)) | `config.rs` | installed by `iso/build.sh`; read-only at runtime |
| `~/.config/luna/prefs.toml` (keys: `lang`, `text_scale`, `auto_pad`, item 14; `audio_sink`, `display_mode`, `display_output`, item 15) | `config.rs` | `config.rs` (atomic write) |
| `~/.config/Moonlight Game Streaming Project/Moonlight.conf` (QSettings, `hosts` array; `srvcert` = paired) | `adapters/moonlight.rs` (read) | `moonlight` (pairing and hosts); `iso/build.sh` (initial values: `gamepadmouse=false`, `backgroundgamepad=false`); the vault owner, after each restore (`pad_keys.rs` sets both keys again, so an old vault cannot turn the pad back on) |
| Wi-Fi profiles (`/etc/NetworkManager/system-connections`) | `adapters/network/nm.rs` (D-Bus); the IPv4 section of the connection in use: `adapters/network/ip.rs` (`Update`) | NetworkManager |
| BT pairings (`/var/lib/bluetooth`) | `adapters/bluetooth/bluez.rs` (D-Bus) | BlueZ |
| `moonlight/conf.tar.enc` on the boot pendrive (Ventoy partition or LUNADATA) | `adapters/vault/owner.rs` (with `format.rs`, `archive.rs`, `locate.rs`) | only the vault owner |
| vault requests and answers (`VaultRefresh`, `VaultOpen`, `VaultCheck`, `VaultSave`, `VaultDelete`, `PrefsRefresh`; `Event::Vault`, `VaultPlace`, `VaultOpened`, `VaultChecked`, `VaultFailed`, `SettingsSaved`, `Prefs`) | `adapters/vault/owner.rs` | channel to the loop in `main.rs` | core (`core/vault.rs`) | the vault |
| `NetReloadConnections` (after a restore) | `adapters/network.rs` (NetworkManager `ReloadConnections`) | channel to the loop in `main.rs` | core (asked after `VaultOpened(Ok)`) | NetworkManager |
| `BtRestart` (after a restore) | `adapters/bluetooth.rs` (systemd `RestartUnit` of `bluetooth.service`, over D-Bus) | channel to the loop in `main.rs` | core (asked after `VaultOpened(Ok)`) | systemd |

Implemented (item 18): the core keeps the session password (`Secret`, zeroized on drop) once an open, a create or a check succeeds. `ConfigDirty` and a preference write with that password in memory autosave: 3 s after the last change, one save at a time (a save asked meanwhile waits for the answer). The save before Power off is the same path; a failure keeps the computer on and the Power tab says so. Save settings: the explanation shows the partition the owner found (`Event::VaultPlace`), then the password the case needs (none, the current one checked by `VaultCheck` before any write, or a new one typed twice). After a restore the core asks `PrefsRefresh` and applies the language, scale and pairing setting; the outputs keep their start values until the next start (audio and display owners are not told).

Hardening (review of item 18): a check decrypts and reads the archive (a wrong password with valid padding is refused there); the first save is `create`, and the owner refuses it when the file exists; a failed first read makes Save settings read the stick before it writes, and `exists` answers an error, never "no file"; the archive refuses every symlink and hard link, and a save checks what it built first. Keyboard text of a password is wiped when the keyboard closes; the drawing side keeps its own copies (see Known debts).

Implemented (item 17): the owner is `adapters/vault/owner.rs` (the rest of its files are listed in the Adapters row). Its
security decisions: the password is a request field (`Secret`, wiped on drop) and goes only to the key derivation;
nothing in argv, env or files; the plaintext tar exists only in memory (`Zeroizing`); the pendrive is found by ID
and only its own disk's partitions count; a restore writes nothing until every entry passed its check; writes never
follow a symlink already under the root; save is `.tmp` + sync + `.bak` + rename + sync of the folder.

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
- Password asked at boot inside the app (item 18: no password on the TTY; Luna asks it first, and the answer comes from the owner, so a wrong one only shows the error) (virtual keyboard, with "Skip"). First time creates the password (twice).
- No pendrive (PXE): returns `Unavailable`, without error; the app works without the vault.

## Language and contracts

- Pairing screen (`ui/screens/pair.slint`) is modal: it covers the tabs. While it waits for the PC only B works: it asks "Cancel pairing?" (A confirms and returns to Home, B keeps waiting). After a result, Accept or Back closes it.
- Code, identifiers and comments in English (project standard). Slint identifiers too: no pt-BR names in `luna/`.
- Repo docs (`ARCH.md`, `README.md`) are in English. Declared exception: `BACKLOG.md` stays in pt-BR (agent control,
  harness rule); it is not repo documentation.
- User-facing texts in pt-BR (main) and en, via `@tr` in the `.slint`, `.po` embedded in
  `i18n/pt_BR/LC_MESSAGES/luna.po`. No text originates in Rust.
- `backgroundgamepad=false` and `gamepadmouse=false` in `Moonlight.conf` (written by `iso/build.sh`) are part of the overlay
  contract (item 16): with them Moonlight ignores the pad while Luna is on top, and the Start hold does not switch on its mouse.
- External contracts stay as strings and do not change without migration: config keys (`moonlight_bin`,
  `moonlight_conf`, `renderer`, `pair_timeout_s`, `network_timeout_s`, `bt_pair_timeout_s`, `bt_connect_timeout_s`, `moon_display`, `moon_usb`, `gamepadmouse`, `backgroundgamepad`), environment variables (`LUNA_CONFIG`, `LUNA_DEBUG_OVERLAY`, `LUNA_TOAST_DEMO` (screenshot knob), `MOON_USB`,
  `MOON_ROOT`, `MOON_ISO_DATA`), format labels (`Salted__`, `srvcert`, `hostname`, `hosts`), Moonlight arguments
  (`list <host> --csv`, `pair <host> --pin N`, `stream <host> <app>`).

## Known debts

| debt | reason | direction of the fix |
|---|---|---|
| volume and brightness keys and F9 in openbox | second declared owner of volume (the owner is `adapters/audio.rs`) | move to Luna with the overlay (slice 16); no brake (openbox) |
| the keys typed on the password keyboard reach Slint as text (`SharedString` copies of the bullets and the key labels, made when a frame is drawn), which Luna cannot wipe | Slint owns the strings it draws; Luna wipes its own buffers (`core/keyboard.rs`, `Secret`) only | none planned: the copies are short-lived and in memory only; revisit if Slint offers a way to draw a password without a copy |
| `adapters/diag.rs` imports `adapters/vault/locate.rs` (via `vault::owner::located_kind`) to report the LUNADATA boot mode | read-only reuse of the boot-device locator, item 17 | move the locator to a shared pure module (e.g. `adapters/bootdev.rs`) used by both owners; no brake |

## Known risks

Accepted risks of the design, with the reason and what would close each one. A risk is not a debt: it has no fix
planned yet, and it is removed or moved to the debts table when it is closed.

| risk | why it is accepted | what would close it |
|---|---|---|
| Auto-pairing (item 14) trusts any device nearby that advertises the gamepad appearance or class while no pad is connected, with the agent accepting its Just Works or confirmation alone. A HID device that can type (a keyboard or a combo device whose class or appearance says gamepad) gets paired and then types into the Luna session. | the policy is meant for the cheap controllers the player brings; a device in pairing mode is in range of the room, and the user sees the notice and the connection as a toast | refuse the automatic pairing of a device whose HID report descriptor has keyboard usages; or pair only with a confirmation the user answers on the screen |

## Maintenance

- If a layer, owner, event or debt changes, this file changes in the same commit as the code.
- The migration that closes a debt removes its line here and, if any, its line in the brake's allowlist, in the same
  commit.
- The debt list only shrinks. A new exception requires a new line with reason and direction.
- The brake `python3 -m unittest tests/test_architecture.py -v` fails if this file is missing, a minimum section or
  their order, if a `luna/src/` module is not cited here, if `slint` appears outside the drawing bridge, if `Command::new`
  or `zbus` appears outside the owners, if an allowlist owner is not cited here, if a `.rs` or `.slint` under `luna/`
  has more than 400 lines without a size-exception, or if a `core/` domain imports another domain.
- The brake covers `luna/` (size) and `luna/src/` (citations and owners). Shell (`iso/*.sh`) and openbox are declared in
  the debt table until the corresponding slice.

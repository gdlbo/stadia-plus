# Stadia+ Desktop

Native desktop companion app and CLI for Stadia+ firmware on Windows and Linux, built with Rust and Slint (`renderer-skia`). Localized in English, Russian, and Simplified Chinese.

This is the only Stadia+ app that can burn the one-time `FIELD_RETURN` eFuse (in-process via the bundled `stadia-unlock` crate) and includes the flashloader binaries directly inside the executable.

## GUI (`stadia-hid-config`)

- **Controller & Settings**: connect over USB HID or Bluetooth LE (`btleplug` on Linux, WinRT BLE on Windows), switch profiles, toggle low-battery warning, runtime CDC debug console, and tournament lock, inspect firmware version, build ID, battery, calibration, and pairing diagnostics, factory reset, or reboot into SDP update mode
- **Tuning & Macros**: full per-profile tuning (schema v2 via `OP_GET_PROFILE_RECORD_V2`/`OP_SET_PROFILE_RECORD_V2`), 16-button remap (Assistant excluded), quick A/B and X/Y swaps, D-pad SOCD, turbo, calibration, 4-slot macro editor, copy settings between profiles, and export/import shareable codes (full option list in [docs/features.md](../docs/features.md#customization-and-tuning))
- **Input tester**: live Stadia pad diagram (`shared/ui`), raw vs tuned stick and trigger previews computed via `stadia_core::shaping`, observed input rate, and 256-sample rolling stick center/drift diagnostics; reads HID gamepads and Windows XInput (`src/gamepad.rs`)
- **Firmware**: validates `.bin` images (size, `@STADIA-BUILD@` stamp, known stock SHA-256 hashes), probes bootloader lock state (`SP`/`SE`/`FR Blank`), runs preflight checks (`91`–`94` serial guard, ≥ 30% unlock / ≥ 10% flash battery gates), burns `FIELD_RETURN` after irreversibility confirmation, runs post-check verification, and drives the SDP (`1fc9:0135`) → flashloader (`15a2:0073`) → NOR write installer (`src/flasher.rs`)
- **Log**: copyable/clearable activity log (also persisted to disk) plus controller host output-report log viewer

## CLI (`stadia-hid-config-cli`)

Scripting and diagnostics over USB or BLE (tuning is GUI-only):

| Group | Commands |
|---|---|
| USB | `info`, `get`, `get-raw`, `bonds`, `set-profile <0..4>`, `save`, `reset`, `interactive`, `pad [seconds]`, `hid-list`, `hid-dump [op]`, `gui` |
| BLE | `ble-scan`, `ble-info`, `ble-get`, `ble-set-profile <n>`, `ble-save`, `ble-reset`, `ble-sdp` |

Profile numbers: `0` Switch Pro, `1` Xbox, `2` Stadia Classic, `3` Stadia BLE, `4` DualSense.

## Linux permissions & data paths

Install the udev rules before running without root — they cover normal controller modes as well as update-mode devices (`1fc9:0135`, `15a2:0073`):

```sh
sudo cp packaging/linux/70-stadia-controller.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Unplug and replug the controller afterwards. Settings and logs are stored in `${XDG_DATA_HOME:-~/.local/share}/StadiaController/`.

## Layout

- `src/desktop.rs`, `src/gui.rs`, `src/gui_pad.rs`, `src/gui_storage.rs`, `src/device_tools/` — GUI entry point, Slint bindings, gamepad feed/preview, log/settings persistence, background device worker (`mod.rs`, `session.rs`, `fuse_ui.rs`, `worker.rs`, `worker_tuning.rs`)
- `src/main.rs` — CLI entry point
- `src/hid.rs`, `src/ble.rs`, `src/ble_winrt.rs` — USB HID, BlueZ/`btleplug`, and Windows WinRT BLE transports
- `src/flasher.rs`, `src/tools_data.rs` — `hidapi` wrapper over `stadia_core::flasher`, `.bin` inspection, local preview shaping, and drift diagnostics
- `src/gamepad.rs` — HID and Windows XInput reader normalized to `PadState`
- `src/protocol.rs`, `src/host_log.rs`, `src/i18n.rs` — protocol re-exports/helpers, host report log reader, translation loader
- `ui/` — Slint views (`views/`), reusable controls (`components/`), `app.slint`, and `theme.slint`
- `locales/` — `.po` translations for `en`, `ru`, and `zh_CN`
- `tests/` — UI, notification, motion, and unit tests
- `packaging/linux/` — udev rules, `.desktop` entry, icon, and Linux archive README

## Building & testing

See [docs/building.md#desktop-app](../docs/building.md#desktop-app).

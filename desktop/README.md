# Stadia+ Desktop

Desktop companion app for the Stadia+ firmware: configure profiles and
tuning, test input, install firmware, and check controller health.
Windows and Linux, English and Russian.

## What it does

- **Controller** — connection status over USB or Bluetooth, profile
  switching, battery and pairing diagnostics
- **Tuning** — the full per-profile setting set: per-stick deadzones and
  curves, trigger windows and hair trigger, remap of all 17 buttons,
  turbo, LED brightness, rumble strength, idle timers, stick center and
  range calibration, export/import of settings as a code
- **Input** — live pad visualization, raw vs tuned values, observed
  report rate, stick drift diagnostics
- **Firmware** — install firmware images over USB with validation
  (size, format, partition, SHA-256), lock-state detection, guided
  update-mode entry, step-by-step progress. See
  [Installing firmware](../docs/install-firmware.md)
- **Log** — activity log with copy/clear, also written to a file

Settings apply immediately and are stored on the controller when you
save; each of the five profiles keeps its own record.

## CLI

The same crate builds a command-line tool for scripting:
`info`, `get`, `set-profile`, `save`, `reset`, `pad`, `hid-list`,
`hid-dump`, and Bluetooth variants (`ble-scan`, `ble-info`, …).
Tuning is GUI-only.

## Build

```sh
cargo build --locked --release --no-default-features --features gui --bin stadia-hid-config
cargo build --locked --release --no-default-features --features cli --bin stadia-hid-config-cli
```

Linux system packages, tests and packaging notes:
[Building from source](../docs/building.md#desktop-app).
On Linux, install the udev rules in `packaging/linux/` to access the
controller without root.

## Layout

| Path | Contents |
|---|---|
| `src/desktop.rs`, `src/gui.rs`, `src/device_tools.rs` | GUI entry, tabs, device operations |
| `src/main.rs` | CLI |
| `src/flasher.rs`, `src/tools_data.rs` | Firmware installer and image validation |
| `src/hid.rs`, `src/ble.rs`, `src/ble_winrt.rs` | USB HID and Bluetooth transports |
| `src/gamepad.rs` | Host gamepad input for the tester |
| `ui/` | Slint views and components |
| `locales/` | English and Russian gettext catalogs |
| `tests/` | UI and unit tests |

Shared protocol, tuning math and UI components live in
[`../shared/`](../shared/README.md).

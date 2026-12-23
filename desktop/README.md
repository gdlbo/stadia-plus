# Stadia+ Desktop

Desktop companion app for the Stadia+ firmware: configure profiles and
tuning, test input, install firmware, and check controller health.
Windows and Linux.

## What it does

- **Controller** — connection status over USB or Bluetooth, profile
  switching, battery and pairing diagnostics
- **Tuning** — the full per-profile setting set: per-stick deadzones and
  curves, trigger windows and hair trigger, remap of 16 buttons
  (Assistant excluded), turbo, macro editor (4 slots of up to 32
  steps), LED brightness, rumble strength, audio vibration, idle
  timers, stick center and
  range calibration, export/import of settings as a code. Macros and
  audio vibration are new and not yet verified on hardware
- **Input** — live pad visualization, raw vs tuned values, observed
  input rate, stick drift diagnostics
- **Firmware** — check the bootloader status, run the checks and guide
  for the one-time unlock (a desktop-only step done by a third-party
  tool; no Stadia+ app does the unlock itself yet, and Android and web
  only check the status) and install firmware over USB, with a file
  check before writing and step-by-step progress. See
  [Installing firmware](../docs/install-firmware.md)
- **Log** — activity log with copy/clear, also written to a file

Settings apply immediately and are stored on the controller when you
save; each of the five profiles keeps its own settings (LED brightness
is shared by all profiles). The interface is available in English,
Russian and Simplified Chinese.

On Linux, install the udev rules in `packaging/linux/` so the app can
open the controller without root.

## CLI

There is also a command-line tool for scripting: `info`, `get`,
`set-profile`, `save`, `reset`, `pad`, `hid-list`, `hid-dump`, and
Bluetooth variants (`ble-scan`, `ble-info`, …). Tuning is in the
graphical app only.

## Building from source

See [Building from source](../docs/building.md#desktop-app).

# Stadia+ Web

Stadia+ in the browser: switch profiles, tune the controller, edit
macros, test input, check the bootloader status and install firmware.
No install needed — open it in Chromium (Chrome or Edge) on a computer
and connect the controller by USB.

Interface in English, Russian and Simplified Chinese.

> Installing firmware is at your own risk — read
> [Installing firmware](../docs/install-firmware.md) first.

## What it does

- **Overview** — connection and battery status, profile switching,
  bootloader status check
- **Tuning** — the full per-profile setting set: per-stick deadzones
  and curves, trigger range and hair trigger, remap of 16 buttons
  (Assistant excluded), turbo, LED brightness, rumble strength, audio
  vibration, idle timers, stick calibration, export/import of
  settings as a code
- **Macros** — editor for 4 slots of up to 32 steps
- **Input test** — live buttons, sticks and triggers
- **Firmware** — install firmware over USB, with a file check before
  writing and step-by-step progress

Settings apply immediately and are stored on the controller when you
save; each of the five profiles keeps its own settings (LED brightness
is shared by all profiles). Macros and audio vibration are new and
have not been verified on hardware yet.

## Requirements and limits

- Chromium on a computer only — Firefox, Safari and phones/tablets
  cannot talk to the controller this way; on a phone use the
  [Android app](../android/README.md)
- USB only: no Bluetooth connection, so the controller must be wired
  while you use the page
- The one-time bootloader unlock cannot be done in a browser. The page
  checks whether the controller is locked and, if it is, points you to
  the Stadia+ desktop app on a Windows or Linux computer — unlocking
  is a desktop-only step done there with the bundled `stadia-unlock`
  crate. A locked controller can still reinstall the official Google
  firmware here
- When installing firmware, the page asks you to pick the controller
  again at each stage and to pick the flashloader files from
  `firmware/tools/stadiatool/data/` in this repository — they are not
  bundled with the page. Keep the tab open until it finishes
- On Linux, install the udev rule `70-stadia-controller.rules` from
  `desktop/packaging/linux/` first, or the browser cannot open the
  controller

## Building and running locally

See [Building from source](../docs/building.md#web-version).

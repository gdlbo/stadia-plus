# Firmware

Custom firmware for the Google Stadia Controller (NXP MIMXRT1061 +
Broadcom BCM43458).

## What it does

- **Five profiles** — Switch Pro, Xbox, Stadia Classic, Stadia BLE and
  DualSense identities, switchable from the apps or with
  [button hotkeys](../docs/hotkeys.md). Each profile has its own tuning
  record and Bluetooth pairing, stored in flash.
- **Polling** — 1000 Hz over USB (250 Hz in Switch mode), paced
  Bluetooth reports (BLE at most every 7.5 ms, Classic every 8 ms,
  Switch Classic every 15 ms).
- **Tuning** — per-stick deadzones and curves, trigger windows and hair
  trigger, remap of all 17 buttons, turbo, LED brightness, rumble
  strength, idle timers, stick calibration. Applied live, saved to
  flash on request.
- **Audio** — USB audio in Stadia and DualSense modes, headset routing
  in Xbox mode.
- **Configuration protocol** — vendor HID over USB and a BLE GATT
  service, used by the desktop and Android apps.

## Contents

- `source/` — firmware implementation, linker scripts, tests, vendored
  codec and cryptography sources
- `base/` — signed stock image used as the template for the NOR image
  layout
- `tools/` — production build, image assembly and validation, flashing
  utilities
- `out/` — generated images, created by the build

## Build

Python 3 and the ARM GNU toolchain (`arm-none-eabi-gcc`). From the
repository root:

```powershell
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1
```

`-DiagnosticCdc` builds with a USB serial console for logs;
`-StartReconnect` makes the Menu button reconnect Bluetooth when
disconnected. Details: [Building from source](../docs/building.md#firmware).

Every build is stamped `<version>+<commit>.<UTC time>` (version from
`firmware/VERSION`). The stamp is compiled into the image behind an
`@STADIA-BUILD@` marker, returned by the controller over the config
protocol, and written next to the image as `.sha256` and `.build.json`
files — so you can always tell exactly which build a `.bin` is before
flashing it.

## Flashing

Use the desktop app's Firmware tab. It enters update mode, loads the
flashloader and writes the image natively over USB HID on Windows and
Linux — no Python, WSL or driver replacement. Custom firmware needs the
one-time `FIELD_RETURN` unlock first; official signed stock images work
on a locked controller.

Full guide, including the unlock, risks and recovery:
[Installing firmware](../docs/install-firmware.md).

The scripts in `tools/` (`flash_win.py`, `flash_prod.ps1`,
`stadiatool/`) remain as reference and recovery tools.

# Firmware

Custom firmware for the Google Stadia Controller.

## What it does

- **Five profiles** — Switch Pro, Xbox, Stadia Classic, Stadia BLE and
  DualSense identities, switchable from the apps or with
  [button hotkeys](../docs/hotkeys.md). Each profile has its own tuning
  and Bluetooth pairing, stored on the controller. The Switch Pro
  profile is for Nintendo Switch, including OLED, and is tested on
  Switch OLED — the console sees it as a genuine Pro Controller
- **Polling** — 1000 Hz over USB (250 Hz in Switch mode), paced
  Bluetooth reports (BLE at most every 7.5 ms, Classic every 8 ms,
  Switch Classic every 15 ms)
- **Tuning** — per-stick deadzones and curves, trigger windows and hair
  trigger, remap of all 17 buttons, turbo, LED brightness (shared by
  all profiles), rumble strength, idle timers, stick calibration.
  Applied live, saved to flash on request
- **Macros and audio vibration** — four macro slots of up to 32 steps
  (buttons, sticks, triggers), started by a button chord and cancelled
  by any other input; optional vibration driven by USB headphone audio
  while the game sends none. Edited in the desktop and web apps. Both
  are new and not yet verified on hardware, including whether macros
  survive power-off
- **Host slots** — up to four Bluetooth hosts per profile, switched
  with Assistant + D-pad Left/Right. New and not yet verified on
  hardware; see [hotkeys](../docs/hotkeys.md#host-slots)
- **Audio** — headset audio over USB in every profile except Switch
  Pro; DualSense also works over Bluetooth Classic, like Switch Pro
  and Stadia Classic, while Xbox and Stadia BLE use Bluetooth LE
- **App connection** — the desktop and Android apps configure the
  controller over USB and Bluetooth; the web version configures it
  over USB. Settings over Bluetooth work only in the Xbox and Stadia
  BLE profiles

## Contents

- `source/` — firmware implementation and tests
- `base/` — stock image used as the template when building
- `tools/` — build and flashing tools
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

Every build shows its version in the apps, so you can tell which build
is installed and which `.bin` file you are about to install.

## Flashing

Use the desktop or web app's Firmware tab. Flashing needs no WSL and
no extra driver (on Linux, install the udev rule from
`desktop/packaging/linux/` first). The one-time unlock before it is a
desktop-only step (Windows or Linux) done by a third-party tool — no
Stadia+ app burns the fuse itself yet — and may need a driver install
or VirtualBox on Windows, depending on the tool. Desktop, Android and
web can all check the lock status. Custom firmware needs that unlock
first; official stock firmware works on a locked controller.
Installing is at your own risk.

Full guide, including the unlock, risks and recovery:
[Installing firmware](../docs/install-firmware.md).

The scripts in `tools/` (`flash_win.py`, `flash_prod.ps1`,
`auto_cycle.ps1`, `stadiatool/`) remain as reference and recovery tools.

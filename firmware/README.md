# Firmware

Custom firmware for the Google Stadia Controller.

## What it does

- **Five profiles** — Switch Pro, Xbox, Stadia Classic, Stadia BLE and
  DualSense, switchable from the apps or with
  [button hotkeys](../docs/hotkeys.md). Each profile has its own tuning
  and Bluetooth pairing, stored on the controller. The Switch Pro
  profile is for Nintendo Switch, including OLED, and is tested on
  Switch OLED — the console sees it as a genuine Pro Controller
- **Polling** — 1000 Hz over USB (250 Hz in Switch mode); over
  Bluetooth, input arrives at most every 7.5 ms on BLE, every 8 ms on
  Classic and every 15 ms in Switch mode
- **Tuning** — per-stick deadzones and curves, trigger windows and hair
  trigger, remap of 16 buttons (Assistant excluded), turbo, LED
  brightness (shared by all profiles), rumble strength, idle timers,
  stick calibration.
  Changes apply immediately and are stored on the controller when you
  save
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
  Pro
- **Wireless** — Switch Pro, Stadia Classic and DualSense use Bluetooth
  Classic; Xbox and Stadia BLE use Bluetooth LE. Settings can be
  changed over Bluetooth only in the Xbox and Stadia BLE profiles; in
  the other three, connect USB to change settings in the apps

Every build shows its version in the apps, so you can tell which build
is installed and which `.bin` file you are about to install.

## Installing

Use the desktop or web app's Firmware tab. Flashing needs no extra
driver (on Linux, install the udev rule from
`desktop/packaging/linux/` first). The one-time unlock before it is a
desktop-only step (Windows or Linux) done with the bundled
`nxp-sdp-overrun` tool — no Stadia+ app does the unlock itself yet.
On Windows, run the Linux unlock tool in WSL and pass the controller through with usbipd; that
is much simpler than setting up a virtual machine. Desktop, Android and
web can all check the lock status. Custom firmware needs that unlock
first; official stock firmware works on a locked controller.
Installing is at your own risk.

Full guide, including the unlock, risks and recovery:
[Installing firmware](../docs/install-firmware.md).

## Building from source

See [Building from source](../docs/building.md#firmware).

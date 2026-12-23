<p align="center">
  <img src="assets/logo.svg" width="160" alt="Stadia+ logo">
</p>

<h1 align="center">Stadia+</h1>

<p align="center">
  <a href="https://github.com/gdlbo/stadia-plus/actions/workflows/desktop.yml"><img src="https://github.com/gdlbo/stadia-plus/actions/workflows/desktop.yml/badge.svg" alt="Desktop"></a>
  <a href="https://github.com/gdlbo/stadia-plus/actions/workflows/android.yml"><img src="https://github.com/gdlbo/stadia-plus/actions/workflows/android.yml/badge.svg" alt="Android"></a>
  <a href="https://github.com/gdlbo/stadia-plus/actions/workflows/firmware.yml"><img src="https://github.com/gdlbo/stadia-plus/actions/workflows/firmware.yml/badge.svg" alt="Firmware"></a>
</p>

Custom firmware and companion apps for the Google Stadia Controller.
One controller, five profiles — Switch Pro, Xbox, Stadia Classic,
Stadia BLE and DualSense — with per-profile tuning you can change from
the desktop, Android or web app, or right on the controller with button
hotkeys.

> **Use at your own risk.** This is experimental, unofficial firmware.
> Installing it requires a one-time, irreversible unlock of the
> controller, and a failed install can brick it. Nobody is responsible
> for damage to your controller — if you are not ready for that, do not
> install it. Read [Installing firmware](docs/install-firmware.md)
> before you start.

## Contents

- [Features](#features)
- [Profiles](#profiles)
- [Polling rates](#polling-rates)
- [Tuning](#tuning)
- [Apps](#apps)
- [Installing firmware](#installing-firmware)
- [Hotkeys](#hotkeys)
- [Building from source](#building-from-source)
- [Credits](#credits)
- [License and trademarks](#license-and-trademarks)

## Features

| Area | What you get |
|---|---|
| Profiles | 5 switchable identities, each with its own tuning, remap and pairing |
| Switch | Switch Pro profile for Nintendo Switch, including OLED — tested on Switch OLED, where the console sees it as a genuine Pro Controller |
| Polling | 1000 Hz over USB (250 Hz in Switch mode) |
| Tuning | Per-stick deadzones and curves, trigger windows, hair trigger, turbo, LED brightness, rumble strength, idle timers |
| Remap | 16 physical buttons, per profile, duplicates allowed; Assistant stays reserved for controller gestures |
| Macros | 4 slots of up to 32 steps, started by a button chord (desktop and web editor) |
| Host slots | Up to 4 Bluetooth hosts per profile, switched on the controller — new, not yet verified on hardware |
| Calibration | Stick centers and range calibration |
| Audio | Headset audio over USB in every profile except Switch Pro; optional vibration driven by that audio |
| Apps | Desktop app (Windows, Linux), Android app and web version (Chromium, USB) |
| Flashing | Built-in installer in the desktop and web apps — flashing itself needs no extra driver |
| Diagnostics | Live input tester, observed input rate, battery and pairing diagnostics, activity log |

## Profiles

Each profile is a complete controller type — Switch Pro, Xbox and so
on — with its own tuning and Bluetooth pairing. Switching reconnects
USB and Bluetooth, and the choice is stored on the controller.

Every profile works both wired over USB and wirelessly — the table
shows which kind of Bluetooth each one uses. Rumble works in all of
them, wired and wireless. Settings can be changed wirelessly only in
the Xbox and Stadia BLE profiles; in the other three, connect USB to
change settings in the apps.

| Profile | Wireless | Notes |
|---|---|---|
| Switch Pro | Bluetooth Classic | For Nintendo Switch, including OLED; tested on Switch OLED and recognized there as an original Pro Controller; 250 Hz over USB, no USB headset audio |
| Xbox | Bluetooth LE | Appears as an Xbox controller, wired and wireless, headset audio over USB, settings over Bluetooth |
| Stadia Classic | Bluetooth Classic | Shows up as "Stadia Controller" — for hosts that expect a classic Bluetooth gamepad |
| Stadia BLE | Bluetooth LE | Shows up as "Stadia BLE" — for hosts that use low-energy Bluetooth, settings over Bluetooth |
| DualSense | Bluetooth Classic | Shows up as "DualSense Wireless Controller", headset audio over USB; basic DualSense only — no gyro, touchpad or adaptive triggers, the Stadia hardware does not have them |

**Stadia Classic or Stadia BLE?** Both are the same Stadia gamepad —
same buttons, sticks, triggers and rumble, and over USB they are
identical, including USB audio. The only difference is the wireless
connection. Classic uses the older Bluetooth that many computers, TVs
and adapters expect from a gamepad. BLE uses the newer low-energy
Bluetooth, like the official Google Bluetooth mode; it uses less
power, and the apps can change settings over it wirelessly, while
Classic settings are changed over USB. Neither is noticeably faster —
how quickly input arrives depends mostly on the host. If one profile
will not pair, or a game does not see the controller, try the other.
Each profile pairs separately, so pair again after switching.

Switch profiles from any app, or on the controller itself:
tap **Assistant**, then press and hold it for 3 seconds —
wait for the LED to blink amber, then press **X** (Xbox),
**Y** (Switch Pro), **B** (Stadia Classic), **A** (Stadia BLE) or
**D-pad Right + B** (DualSense). Holding **Assistant** for 1 second
shows the current profile as LED blinks. Full list:
[Hotkeys](docs/hotkeys.md).

## Polling rates

Rates are fixed per profile — there is no setting to change, the
values below are what each host accepts reliably.

| Transport | Rate |
|---|---|
| USB, all profiles except Switch | 1000 Hz (1 ms) |
| USB, Switch Pro | 250 Hz (4 ms) |
| Bluetooth LE | At most every 7.5 ms (~133/s) |
| Bluetooth Classic | At most every 8 ms (125/s); Switch mode every 15 ms (~67/s) |

The desktop tester shows the observed input rate, so you can check
what your host actually delivers.

## Tuning

Every profile stores its own settings on the controller. Changes apply
immediately and are stored when you save.

- **Sticks** — deadzone (0–40%) and response curve (linear, precision
  or fast) for each stick, outer and anti-deadzone, deadzone shape,
  axis inversion and stick swap
- **Triggers** — shorter pull range, hair trigger (fires with a light
  touch) and a click point for games that read triggers as buttons
- **Buttons** — remap 16 physical buttons per profile (Assistant is
  reserved for controller gestures), turbo 2–30 presses/s per output
  button
- **Macros** — 4 slots of up to 32 steps (buttons, sticks, triggers),
  started by pressing the slot's trigger buttons together; any other
  input cancels playback. Edited in the desktop and web apps
- **Controller** — LED brightness (shared by all profiles; while
  charging the light shows the charge instead), rumble strength, idle
  power-off timers, low-battery warning, and optional audio vibration:
  USB headphone audio drives the motors while the game sends no
  vibration of its own (not in DualSense mode)
- **Sharing** — export a profile's settings as a code and import it on
  another controller (desktop and web), or copy settings between
  profiles (desktop)

The desktop and web apps expose the full set; the Android app covers
the common settings (single deadzone and curve, trigger range, remap,
LED, rumble, idle, calibration). Macros, host slots and audio
vibration are new and have not been verified on hardware yet; treat
them as experimental.

## Apps

**Desktop** (Windows and Linux) — switch profiles, tune the
controller, edit macros, test input, check the bootloader status and
install firmware. See [desktop/README.md](desktop/README.md)

**Android** — switch profiles, tune the controller, test input and
check the bootloader status over USB or Bluetooth. See
[android/README.md](android/README.md)

**Web** (Chromium on a computer, USB only) — switch profiles, tune
the controller, edit macros, test input, check the bootloader status
and install firmware. See [web/README.md](web/README.md)

All three are available in English, Russian and Simplified Chinese.
All three can check whether a controller is locked; the one-time
unlock itself is a desktop-only step done with the bundled
`nxp-sdp-overrun` tool (see
[Installing firmware](docs/install-firmware.md)).

## Installing firmware

1. **Unlock once** — permanent, cannot be undone. It is a desktop-only
   step: the Stadia+ desktop app (Windows or Linux) runs the checks
   and guides you, and the bundled `nxp-sdp-overrun` tool does the
   actual unlock. On
   Windows the easy way is WSL: install Ubuntu with `wsl --install`,
   pass the controller through with usbipd, and run the Linux unlock
   tool there — no virtual machine and no driver replacement. The
   step-by-step guide has the exact commands
2. **Install from the desktop or web app** — Firmware tab, choose an
   image, press **Install firmware**. Flashing itself needs no extra
   driver; in the web version you also pick the flashloader files
   from this repository when asked
3. **Re-pair Bluetooth** — delete the old pairing on the host and pair
   again, or buttons and rumble may behave like the old profile

You can go back to the official Google firmware the same way; the
unlock stays, stock still runs fine. Step by step, with risks and
recovery: [docs/install-firmware.md](docs/install-firmware.md).

## Hotkeys

Profile switching, pairing, calibration, brightness, update mode:
[docs/hotkeys.md](docs/hotkeys.md)

## Building from source

Desktop, Android, web and firmware: [docs/building.md](docs/building.md)

## Credits

- [GaryOderNichts](https://github.com/GaryOderNichts/StadiaController) —
  `stadiatool`, whose flashloader files the desktop and web firmware
  installers use
- [tchebb](https://codeberg.org/tchebb/nxp-sdp-overrun) — Thomas Hebb's
  `nxp-sdp-overrun`, the bundled unlock tool in
  [tools/nxp-sdp-overrun](tools/nxp-sdp-overrun) (GPL-3.0-only)

Other third-party components keep their own licenses; see the license
files in the directories that include them.

## License and trademarks

This project is not affiliated with Google, Microsoft, Nintendo or
Sony. Stadia, Xbox, Nintendo Switch and DualSense are trademarks of
their owners; the controller identities are used for compatibility
with hosts and games.

Only do this to a controller you own, at your own risk.

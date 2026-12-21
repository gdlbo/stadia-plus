# Stadia+

[![Desktop](https://github.com/gdlbo/stadia-plus/actions/workflows/desktop.yml/badge.svg)](https://github.com/gdlbo/stadia-plus/actions/workflows/desktop.yml)
[![Android](https://github.com/gdlbo/stadia-plus/actions/workflows/android.yml/badge.svg)](https://github.com/gdlbo/stadia-plus/actions/workflows/android.yml)
[![Firmware](https://github.com/gdlbo/stadia-plus/actions/workflows/firmware.yml/badge.svg)](https://github.com/gdlbo/stadia-plus/actions/workflows/firmware.yml)

Custom firmware and companion apps for the Google Stadia Controller.
One controller, five personalities — Switch Pro, Xbox, Stadia Classic,
Stadia BLE and DualSense — with per-profile tuning you can change from
the desktop or Android app, or right on the controller with button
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
- [Project layout](#project-layout)
- [Credits](#credits)
- [License and trademarks](#license-and-trademarks)

## Features

| Area | What you get |
|---|---|
| Profiles | 5 switchable identities, each with its own tuning, remap and pairing |
| Polling | 1000 Hz over USB (250 Hz in Switch mode), paced Bluetooth reports |
| Tuning | Per-stick deadzones and curves, trigger windows, hair trigger, turbo, LED brightness, rumble strength, idle timers |
| Remap | All 17 physical buttons, per profile, duplicates allowed |
| Calibration | Stick centers and range calibration |
| Audio | USB audio in Stadia and DualSense modes; headset routing in Xbox mode |
| Apps | Desktop GUI + CLI (Windows, Linux) and Android app |
| Flashing | Built-in firmware installer in the desktop app — no Python, WSL or driver replacement |
| Diagnostics | Live input tester, observed report rate, battery and pairing diagnostics, activity log |

## Profiles

Each profile is a complete identity the controller presents to the host,
with its own tuning record and Bluetooth pairing. Switching reconnects
USB and Bluetooth, and the choice is stored on the controller.

| Profile | Connection | Notes |
|---|---|---|
| Switch Pro | Bluetooth Classic | 250 Hz over USB, the rate the console accepts |
| Xbox | Bluetooth LE + XUSB over USB | Xbox identity on both transports, headset audio |
| Stadia Classic | Bluetooth Classic | Original Stadia identity, USB audio |
| Stadia BLE | Bluetooth LE | Original Stadia identity over BLE, USB audio |
| DualSense | USB | DualSense identity, USB audio |

Switch profiles from either app, or on the controller itself:
tap **Assistant**, then hold **Assistant** for 3 seconds until the LED
blinks amber, then press **X** (Xbox), **Y** (Switch Pro),
**B** (Stadia Classic), **A** (Stadia BLE) or **D-pad Right + B**
(DualSense). Holding **Assistant** for 1 second shows the current
profile as LED blinks. Full list: [Hotkeys](docs/hotkeys.md).

## Polling rates

Rates are fixed per profile in firmware — there is no setting to change,
because the values below are what each host type accepts reliably.

| Transport | Rate |
|---|---|
| USB, all profiles except Switch | 1000 Hz (1 ms) |
| USB, Switch Pro | 250 Hz (4 ms) |
| Bluetooth LE | At most every 7.5 ms (~133/s) |
| Bluetooth Classic | At most every 8 ms (125/s); Switch mode every 15 ms (~67/s) |

The desktop tester shows the observed input rate, so you can verify what
your host actually delivers.

## Tuning

Every profile stores its own settings on the controller. Changes apply
immediately and are written to flash when you save.

- **Sticks** — deadzone (0–40%) and response curve for each stick,
  axis inversion, stick swap, and more fine-tuning options
- **Triggers** — shorter pull range and hair trigger (fires with a
  light touch)
- **Buttons** — remap all 17 physical buttons per profile, turbo
  2–30 presses/s per output button
- **Controller** — LED brightness, rumble strength, idle power-off
  timers, low-battery warning
- **Sharing** — export a profile's settings as a code and import it on
  another controller, or copy settings between profiles (desktop)

The desktop app exposes the full set; the Android app covers the common
settings (single deadzone and curve, trigger range, remap, LED, rumble,
idle, calibration).

## Apps

**Desktop** (Windows and Linux) — GUI with Controller, Tuning, Input,
Firmware and Log tabs, plus a CLI for scripting. The Firmware tab
installs firmware images and shows controller status, battery and
pairing diagnostics. See [desktop/README.md](desktop/README.md).

**Android** — controller status, tuning and input test over USB or
Bluetooth, with Material You theming. See
[android/README.md](android/README.md).

There is also a small [Python library and CLI](python/README.md) for
basic operations. It is the simplest way to talk to the controller from
a script, but it does not cover tuning.

## Installing firmware

Short version:

1. **Unlock once.** The controller only accepts custom firmware after
   a one-time unlock. It is permanent and cannot be undone by any
   firmware or reset. Stadia+ does not unlock controllers itself — use
   one of the unlock tools linked in the guide.
2. **Install from the desktop app.** Open the Firmware tab, choose an
   image, press **Install firmware**. The app puts the controller into
   update mode, writes the image and restarts it. No Python, WSL,
   Zadig or driver replacement needed.
3. **Re-pair Bluetooth.** Delete the old pairing on the host and pair
   again, otherwise buttons and rumble may behave like the old profile.

You can always go back to the official Google firmware the same way.
The unlock stays, but stock firmware still runs fine.

Step-by-step guide with requirements, risks and recovery:
[docs/install-firmware.md](docs/install-firmware.md).

## Hotkeys

Button combinations for switching profiles, pairing, calibration,
brightness and entering update mode:
[docs/hotkeys.md](docs/hotkeys.md).

## Building from source

Desktop, Android and firmware build instructions, toolchains and CI:
[docs/building.md](docs/building.md).

## Project layout

| Directory | Contents |
|---|---|
| [`firmware/`](firmware/README.md) | Controller firmware (C, NXP i.MX RT1061) and flashing tools |
| [`desktop/`](desktop/README.md) | Desktop GUI and CLI (Rust + Slint) |
| [`android/`](android/README.md) | Android app (Kotlin + Rust + Slint) |
| [`shared/`](shared/README.md) | Code shared by the desktop and Android apps |
| [`python/`](python/README.md) | Python library, CLI and minimal GUI |
| [`docs/`](docs/) | Guides: [installing firmware](docs/install-firmware.md), [hotkeys](docs/hotkeys.md), [building](docs/building.md) |

## Credits

- [GaryOderNichts](https://github.com/GaryOderNichts/StadiaController) —
  `stadiatool`, included in `firmware/tools/` and used by the firmware
  installer

Other third-party components keep their own licenses; see the license
files in the directories that include them.

## License and trademarks

This project is not affiliated with Google, Microsoft or NXP. Stadia,
Xbox, DualSense and i.MX are trademarks of their owners; the controller
identities are used for compatibility with hosts and games.

Installing firmware can brick a controller and voids any warranty.
Only do this to a controller you own, at your own risk.

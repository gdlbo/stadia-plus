# Stadia+

[![Desktop](https://github.com/gdlbo/stadia-plus/actions/workflows/desktop.yml/badge.svg)](https://github.com/gdlbo/stadia-plus/actions/workflows/desktop.yml)
[![Android](https://github.com/gdlbo/stadia-plus/actions/workflows/android.yml/badge.svg)](https://github.com/gdlbo/stadia-plus/actions/workflows/android.yml)
[![Firmware](https://github.com/gdlbo/stadia-plus/actions/workflows/firmware.yml/badge.svg)](https://github.com/gdlbo/stadia-plus/actions/workflows/firmware.yml)

Custom firmware and companion apps for the Google Stadia Controller.
One controller, five personalities — Switch Pro, Xbox, Stadia Classic,
Stadia BLE and DualSense — with per-profile tuning you can change from
the desktop or Android app, or right on the controller with button
hotkeys.

> **Status:** experimental. The firmware runs on the authors' controllers
> and is built in CI, but it is not a finished product. Installing it
> requires a one-time, irreversible unlock of the controller (see
> [Installing firmware](docs/install-firmware.md)). Read the warnings
> there before you start.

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
| Apps | Desktop GUI + CLI (Windows, Linux) and Android app, English and Russian |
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
| Bluetooth LE | Report on change, at most every 7.5 ms (~133/s), connection interval 7.5–11.25 ms requested |
| Bluetooth Classic | At most every 8 ms (125/s); Switch mode every 15 ms (~67/s) |

The desktop tester shows the observed input rate, so you can verify what
your host actually delivers.

## Tuning

Every profile stores its own settings on the controller. Changes apply
immediately and are written to flash when you save.

- **Sticks** — separate deadzone (0–40%) and response curve
  (linear, precision, fast) for each stick, outer zone, anti-deadzone,
  radial or per-axis deadzone shape, axis inversion, stick swap
- **Triggers** — start/full window for a shorter pull, digital click
  point with hysteresis (hair trigger)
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

Both apps are available in English and Russian and follow the system
language, with a manual switch in settings.

There is also a small [Python library and CLI](python/README.md) for
basic operations. It is the simplest way to talk to the controller from
a script, but it does not cover tuning.

## Installing firmware

Short version:

1. **Unlock once.** Custom firmware only runs after the controller's
   `FIELD_RETURN` eFuse is burned. This is permanent: secure boot is
   disabled forever, and it cannot be undone by any firmware or reset.
   Stadia+ detects the lock state but does not burn fuses itself — use
   one of the community unlock tools linked in the guide.
2. **Install from the desktop app.** Open the Firmware tab, choose an
   image, press **Install firmware**. The app puts the controller into
   update mode, writes the image and restarts it. No Python, WSL,
   Zadig or driver replacement needed.
3. **Re-pair Bluetooth.** Delete the old pairing on the host and pair
   again, otherwise buttons and rumble may behave like the old profile.

Official Google-signed stock firmware can be installed without the
unlock, and going back to stock is always possible the same way — the
fuse stays burned, but stock firmware still runs.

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
| [`shared/`](shared/README.md) | Shared protocol, tuning math, localization and UI components |
| [`python/`](python/README.md) | Python library, CLI and minimal GUI |
| [`docs/`](docs/) | Guides: [installing firmware](docs/install-firmware.md), [hotkeys](docs/hotkeys.md), [building](docs/building.md) |

## Credits

Stadia+ stands on community research into the Stadia Controller. Thanks
to:

- [Thomas Hebb](https://codeberg.org/tchebb/nxp-sdp-overrun) —
  `nxp-sdp-overrun`, the BootROM SDP exploit every unlock tool is built on
- [GaryOderNichts](https://github.com/GaryOderNichts/StadiaController) —
  `stadiatool` and the write-up of Google's flashing process
- [TommyLiu06](https://github.com/TommyLiu06/Stadia-Xbox-Firmware) —
  Xbox firmware, Linux flashing path, Bluetooth rumble diagnosis
- [wxl0055](https://github.com/wxl0055/stadia-xbox-controller-firmware) —
  Xbox firmware builds, [Windows fuse tool](https://github.com/wxl0055/stadia-fuse-tool) and flasher
- [nihong2077](https://github.com/nihong2077/stadia-hab-unlock) —
  Windows unlock via a Tiny Core Linux VM, no driver replacement

Third-party components keep their own licenses; see the license files in
the directories that vendor them.

## License and trademarks

This project is not affiliated with Google, Microsoft or NXP. Stadia,
Xbox, DualSense and i.MX are trademarks of their owners; the controller
identities are used for compatibility with hosts and games.

Flashing firmware and burning eFuses can brick a controller and voids
any warranty. Only do this to a controller you own, and only if you
accept the risk.

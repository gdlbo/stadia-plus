<p align="center">
  <img src="assets/logo.svg" width="160" alt="Stadia+ logo">
</p>

<h1 align="center">Stadia+</h1>

<p align="center">
  Custom firmware and companion apps for the Google Stadia Controller
</p>

<p align="center">
  Created by <a href="https://github.com/kr3st1k">Kr3st1k</a> and <a href="https://github.com/gdlbo">@gdlbo</a>
</p>

<p align="center">
  <a href="https://github.com/kr3st1k/stadia-plus/actions/workflows/desktop.yml"><img src="https://github.com/kr3st1k/stadia-plus/actions/workflows/desktop.yml/badge.svg" alt="Desktop"></a>
  <a href="https://github.com/kr3st1k/stadia-plus/actions/workflows/android.yml"><img src="https://github.com/kr3st1k/stadia-plus/actions/workflows/android.yml/badge.svg" alt="Android"></a>
  <a href="https://github.com/kr3st1k/stadia-plus/actions/workflows/firmware.yml"><img src="https://github.com/kr3st1k/stadia-plus/actions/workflows/firmware.yml/badge.svg" alt="Firmware"></a>
</p>

<p align="center">
  <a href="docs/features.md">Features</a> ·
  <a href="docs/install-firmware.md">Install</a> ·
  <a href="docs/hotkeys.md">Hotkeys</a> ·
  <a href="https://kr3st1k.github.io/stadia-plus/">Web App</a> ·
  <a href="docs/building.md">Build</a>
</p>

> [!WARNING]
> **Use at your own risk.** This is unofficial custom firmware. Installing custom firmware requires a permanent, one-time unlock of the controller, and a bad install can brick it. Read [docs/install-firmware.md](docs/install-firmware.md) before you start.

## Overview

Stadia+ turns a Google Stadia Controller into a multi-profile gamepad with per-profile tuning and Bluetooth pairings stored right on the controller.

- **Five profiles**: Switch Pro (tested on Switch OLED), Xbox, Stadia Classic, Stadia BLE, and basic DualSense (no gyro, touchpad, or adaptive triggers) — see [Features & profiles](docs/features.md#profiles)
- **Wired and wireless**: fixed 1000 Hz USB (250 Hz in Switch Pro mode), Bluetooth with rumble on every profile, and USB headset audio in every profile except Switch Pro
- **On-controller tuning**: per-profile stick and trigger tuning, 16-button remap (Assistant reserved for gestures), turbo, calibration, LED brightness, rumble strength, and tournament lock
- **Companion apps & built-in flasher**: configure from Windows, Linux, Android, or desktop Chrome/Edge; unlock once on desktop and flash over USB from desktop, Android, or web

For the full feature breakdown, polling rates, macros, multi-host Bluetooth slots, and audio vibration, see [docs/features.md](docs/features.md).

## Companion apps

| App | Platform | Connection | Best for |
|---|---|---|---|
| [Desktop](desktop/README.md) | Windows, Linux | USB, Bluetooth | Unlocking, flashing, full tuning, macros, and input testing |
| [Android](android/README.md) | Android | USB, Bluetooth | Full tuning, macros, input testing, lock checks, and USB flashing on the go |
| [Web](web/README.md) | Chrome/Edge on PC | USB only | Full tuning, macros, input testing, and flashing with no install |

Only the **Desktop** app can unlock the controller.

## Quick start

1. **Download**: grab prebuilt desktop app, Android APK, and firmware images from the [Actions tab](https://github.com/kr3st1k/stadia-plus/actions) — or open [Stadia+ Web](https://kr3st1k.github.io/stadia-plus/) in desktop Chrome or Edge
2. **Unlock once & flash over USB**: unlock on Windows or Linux in the desktop app, then flash the `.bin` from the desktop, Android, or web app (stock Google firmware can always be flashed back)
3. **Re-pair Bluetooth**: delete old pairings on your devices and pair again

Full walkthrough, safety checks, and recovery notes: [docs/install-firmware.md](docs/install-firmware.md).

## Documentation

- [Features](docs/features.md) — profiles, polling rates, tuning, input tester, macros, and app comparison
- [Installing firmware](docs/install-firmware.md) — one-time unlock, USB flashing, returning to stock, and troubleshooting
- [Hotkeys](docs/hotkeys.md) — switching profiles on the controller, brightness, host slots, tournament lock, and update mode
- [Building from source](docs/building.md) — compiling firmware and apps locally

## Repository

| Directory | What's inside |
|---|---|
| [`firmware/`](firmware/README.md) | Custom controller firmware, build scripts, and tests |
| [`desktop/`](desktop/README.md) | Windows and Linux app plus command-line tool |
| [`android/`](android/README.md) | Android companion app |
| [`web/`](web/README.md) | Browser app for Chrome and Edge on a computer |
| [`stadia-unlock/`](stadia-unlock/README.md) | Unlock tool used by the desktop app and available standalone |
| [`shared/`](shared/README.md) | Shared protocol, tuning math, lock checks, and controller UI |
| `docs/` | Feature reference, install guide, hotkeys, and build instructions |

## Credits & trademarks

- [GaryOderNichts/StadiaController](https://github.com/GaryOderNichts/StadiaController) — `stadiatool` flashloader files used when flashing firmware
- [tchebb/nxp-sdp-overrun](https://codeberg.org/tchebb/nxp-sdp-overrun) — Thomas Hebb's unlock exploit, rewritten in `stadia-unlock/`

Not affiliated with Google, Microsoft, Nintendo, or Sony. Stadia, Xbox, Nintendo Switch, and DualSense are trademarks of their respective owners and are used here only for compatibility.

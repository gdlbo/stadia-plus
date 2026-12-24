# Installing firmware

How to unlock a Stadia Controller once and install Stadia+ firmware from the desktop, Android, or web app.

> **Use at your own risk.** Unlocking is permanent, a bad flash can brick the controller, and the warranty is gone. Stop here if that is not acceptable.

## Before you start

- **The unlock is permanent**: custom firmware only runs after a one-time unlock that no firmware, reset, or tool can undo. You can always go back to Google's stock firmware, and stock still installs on locked controllers (skip straight to [Step 2](#2-install-the-firmware) if reinstalling stock)
- **Only your own controller**: do not unlock hardware you do not own
- **Serial number check**: controllers starting with `91`–`94` are engineering samples and are blocked by the unlock checks — do not try to bypass this
- **Power and cable**: charge first (30 minutes is plenty; unlocking blocks below 30% when readable, flashing blocks below 10%) and plug directly into the computer with a USB-C data cable, no hub

## 1. Unlock (one time)

Checking lock status works everywhere (desktop, Android, web). Performing the unlock is **desktop-only** (Windows or Linux), built into the Stadia+ desktop app via the bundled `stadia-unlock` crate (a Rust rewrite of Thomas Hebb's [nxp-sdp-overrun](https://codeberg.org/tchebb/nxp-sdp-overrun)).

### Step 1 — Run the preflight checks

Put the controller in [update mode](#entering-update-mode) and open the desktop app's **Firmware** tab (Android and web show the same checks under **Bootloader status**). It checks lock state, the `91`–`94` serial guard, and battery level. Fix any failing check before continuing.

### Step 2 — Unlock in the desktop app

Keep the controller in update mode, then in the desktop app's **Firmware** tab:

1. Tick **I understand: the unlock is one-time and irreversible**
2. Press **Burn FIELD_RETURN eFuse (permanent)**

The button stays disabled until every check passes. No Python, WSL, or extra driver is needed on Windows or Linux (on Linux, install `desktop/packaging/linux/70-stadia-controller.rules` first).

#### Standalone CLI

Download `stadia-unlock-windows-x64` or `stadia-unlock-linux-x64` from the [Actions tab](https://github.com/kr3st1k/stadia-plus/actions), or build from `stadia-unlock/`:

```sh
cd stadia-unlock
cargo build --locked --release
sudo ./target/release/stadia-unlock --permanent
```

Type `REOPEN` when prompted. On Windows, run from an elevated terminal. Use `-w FILE` to write the payload to a file instead of sending it; see [stadia-unlock/README.md](../stadia-unlock/README.md).

#### Third-party Windows fallbacks

Only use these if neither the desktop app nor the CLI works on your machine:

- [stadia-fuse-tool](https://github.com/wxl0055/stadia-fuse-tool) — native Windows 10/11 tool; installs a WinUSB driver via its button or Zadig (that driver can later hide the controller from Stadia+, see [Step 2](#2-install-the-firmware))
- [stadia-hab-unlock](https://github.com/nihong2077/stadia-hab-unlock) — runs from a small Linux VM in VirtualBox so no Windows driver is replaced

After unlocking, the controller restarts into update mode with a new product name:

- `SP Blank RT Family` — locked
- `FR Blank RT Family` — unlocked and ready for custom firmware
- Anything else — state unknown; do not flash custom firmware until resolved

Windows Device Manager can show a cached name, so trust what Stadia+ reports.

### Step 3 — Confirm the unlock

Reconnect the **same** controller in update mode and press **Check the result** in the desktop Firmware tab (or **Check status** under **Bootloader status** in Android):

- **Unlock confirmed**: `FR Blank` in update mode — proceed to [Step 2](#2-install-the-firmware) and never unlock this controller again
- **Still locked**: still `SP`/`SE Blank` — re-enter update mode and retry
- **Result unknown**: name matches neither family — power off fully, re-enter update mode, and re-check
- **Not reconnected in update mode**: no device detected in update mode — reconnect and enter update mode first
- **Different controller**: serial number does not match Step 1 — reconnect the original controller

## Entering update mode

Update mode works regardless of installed firmware, including broken builds:

1. Unplug USB. If the controller is on, hold **Stadia** for ~4 seconds to power it off
2. Hold **Options** (`···`) while plugging USB-C back in, then release. The status light stays off
3. Press **Options + Assistant + A + Y** together for about a second

The controller appears as `SP Blank RT Family` (locked) or `FR Blank RT Family` (unlocked) and stays in update mode until power is removed. If nothing appears, hold **Stadia** up to 10 seconds unplugged and retry with a different cable or direct port.

Once Stadia+ firmware is running over USB, the desktop app enters update mode automatically.

## 2. Install the firmware

Use the desktop app (Windows or Linux), the [Android app](../android/README.md) (USB OTG), or the [web app](../web/README.md) (desktop Chromium) over **USB** — Bluetooth cannot flash firmware. No Python or extra driver is needed.

- **Linux**: install `desktop/packaging/linux/70-stadia-controller.rules` first so the app or browser can access hidraw devices
- **Web**: flashloader files are not bundled with the site; select them from `firmware/tools/stadiatool/data/` when prompted
- **Windows (after `stadia-fuse-tool` or Zadig)**: if update mode is hidden from Stadia+, uninstall that device and its WinUSB driver in Device Manager, replug, and let Windows restore its standard HID driver

Steps:

1. Open the **Firmware** tab to check connection and lock state
2. Choose a `.bin` file (validated before writing); only install firmware you trust
3. Click **Install firmware** and confirm. Keep the cable plugged in until finished
4. Follow any prompt:
   - Desktop + Stadia+ over USB switches into update mode automatically
   - Web asks you to select the controller again at each stage
   - Stock or unknown firmware waits while you enter update mode by hand
   - Locked controllers reject custom images but allow official stock images
5. Wait for completion and automatic reconnect (if it does not reconnect, replug and click **Connect**)

## 3. After installing

- Delete old Bluetooth pairings on every host and pair again so cached profiles do not mix up buttons or break rumble
- Check buttons, sticks, triggers, and rumble over USB and Bluetooth (desktop Input tab)
- Having USB and Bluetooth connected at the same time shows two controllers — that is normal
- Pick profiles and tuning in any app or with [hotkeys](hotkeys.md)

## Going back to stock

Install an official Google firmware `.bin` the same way from the Firmware tab. It works on both locked and unlocked controllers; the unlock stays permanent, and stock firmware runs normally with it.

## Troubleshooting

| Symptom | Fix |
|---|---|
| Not detected in update mode | Try a different data cable and direct port without a hub; power off fully and repeat the sequence. On Windows, uninstall any WinUSB driver left behind by `stadia-fuse-tool` or Zadig |
| App says the controller is locked | Complete the unlock ([Step 1](#1-unlock-one-time)), or flash an official stock image |
| Still shows `SP` after unlock | Re-enter update mode and retry; ignore cached Device Manager names |
| Mixed-up buttons or no rumble on Bluetooth | Delete the pairing on the host and pair again |
| Unresponsive after a failed flash | Enter update mode by hand and flash a known-good image |
| Will not power off | Unplug USB and hold **Stadia** for up to 10 seconds |

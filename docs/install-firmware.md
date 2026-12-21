# Installing firmware

How to unlock a Stadia Controller once and install Stadia+ firmware from
the desktop app.

> **Use at your own risk.** Unlocking is permanent, installing firmware
> can brick the controller, and the warranty is gone. Nobody is
> responsible for damage to your controller. If that is not acceptable,
> stop here.

## Before you start

- **The unlock is permanent.** The controller only accepts custom
  firmware after a one-time unlock. No firmware, reset or tool can undo
  it. You can always go back to stock firmware, but the unlock stays
- **Only your own controller.** Do not unlock a controller that is not
  yours, is under warranty, or belongs to an employer. The warranty is
  gone after this
- **Check the serial number.** Controllers whose serial starts with
  `91`–`94` are engineering samples and are not supported. The unlock
  tools refuse them; do not try to work around that
- **Bricking is possible.** Unplugging the cable mid-install or
  installing a wrong file can leave the controller unusable. Recovery
  usually works, but it is not guaranteed
- **Prepare:** charge the controller (30 minutes is a good rule), use a
  USB-C data cable, plug directly into the computer without a hub

Official Google firmware does not need the unlock — to reinstall
stock, skip to [Install](#2-install-the-firmware).

## 1. Unlock (one time)

Stadia+ shows whether a controller is locked, but unlocking itself
is done with one of the community tools. The desktop app's Firmware tab
runs the checks around it — update mode, locked/unlocked/unknown state,
the `91`–`94` serial guard, battery, and confirming you understand the
unlock is irreversible — and confirms `FR Blank` after you reconnect.
It never burns the fuse itself:

No WSL is needed for any of this. What you need depends on the tool:

| Your system | Tool | What it needs |
|---|---|---|
| Windows | [stadia-fuse-tool](https://github.com/wxl0055/stadia-fuse-tool) | Windows 10/11. One-time install of a WinUSB driver for the controller in update mode — the tool has an **Install USB driver** button (asks for administrator rights; installing it manually with Zadig also works). Windows may warn that the program is unsigned |
| Windows | [stadia-hab-unlock](https://github.com/nihong2077/stadia-hab-unlock) | VirtualBox 7.x. Unlocks from a small Linux virtual machine, so no driver is replaced |
| Linux | [Stadia-Xbox-Firmware](https://github.com/TommyLiu06/Stadia-Xbox-Firmware) | Linux scripts, needs sudo. No driver install |
| macOS | — | No ready-made unlock tool, and no Stadia+ desktop app either. Use a Windows or Linux computer |

All of them work the same way: put the controller into update mode
(below), confirm the warning, and the tool unlocks it. The controller
restarts into update mode with a new name:

- `SP Blank RT Family` — locked, secure boot on
- `FR Blank RT Family` — unlocked, ready for custom firmware
- Anything else in update mode — lock state unknown; the app treats it
  as not unlocked and will not install custom firmware until the state
  can be read

If the name is already `FR`, the controller is unlocked and you never
need to do this again. On Windows the name in Device Manager can be
outdated — trust what the tool or the Stadia+ app reports.

If the name stays `SP`, enter update mode again and retry. A failed
attempt does not normally damage anything.

## Entering update mode

Update mode works no matter what firmware is installed, which is also
why it is the recovery path.

1. Unplug the USB cable. If the controller is on, hold the **Stadia**
   button (center) for about 4 seconds to power it off
2. Hold **Options** (the `···` button, left of the D-pad) while plugging
   the USB-C cable back in, then release Options. The status light
   stays off
3. Press **Options + Assistant + A + Y** together for about a second

The controller now shows up as `SP Blank RT Family` (locked) or
`FR Blank RT Family` (unlocked). It stays in update mode until power
is removed.

If nothing appears: power off by holding **Stadia** for about
4 seconds (hold longer, up to 10, if it seems stuck), then repeat from
step 1 with a different cable or port and no hub.

You only need to do this by hand for the unlock, or when the installed
firmware is stock or broken. With Stadia+ firmware already running, the
desktop app enters update mode by itself.

## 2. Install the firmware

Use the desktop app ([build it](../docs/building.md) or take a CI
artifact). Flashing works on Windows and Linux; the controller must be
connected by USB — Bluetooth cannot be used for flashing.

Flashing itself needs no WSL, no Python and no extra driver: the app
talks to the controller in update mode as a plain USB device, the way
Windows and Linux already see it. On Linux, install the udev rule from
`desktop/packaging/linux/` first so the app can open the controller
without root.

One Windows exception: if you unlocked with stadia-fuse-tool or Zadig,
the WinUSB driver it installed can hide the controller from the app in
update mode. If the app does not see it, uninstall that device and its
driver in Device Manager, replug the controller, and let Windows bind
its standard driver again.

1. Open the **Firmware** tab. It shows whether the controller is
   connected, locked or unlocked
2. Choose a firmware file: **Choose .bin file**, or one of the bundled
   releases. The app checks the file before writing. Only install
   firmware from sources you trust
3. Press **Install firmware** and confirm. Keep the cable connected
   until it finishes
4. What happens next depends on the current state:
   - Stadia+ firmware over USB: the app switches the controller into
     update mode itself and continues automatically
   - Stock or unknown firmware: the app waits while you enter update
     mode by hand (steps above)
   - Locked controller (`SP Blank`) with a custom image: the app stops
     and explains that the unlock has to happen first. Official stock
     images are allowed on a locked controller
5. Wait for it to finish. Afterwards the app reconnects and checks the
   controller. If it cannot reconnect by itself, replug the cable and
   press **Connect**

## 3. After installing

- **Delete the old Bluetooth pairing** on every host and pair again.
  Hosts cache the old profile; with a stale pairing, buttons can be
  mixed up and rumble may not work
- Check buttons, sticks, triggers and rumble, wired and over
  Bluetooth — the desktop Input tab shows live input
- USB and Bluetooth at the same time appear as two controllers;
  that is normal
- Pick your profile and tuning in the app, or with
  [hotkeys](hotkeys.md). Settings are stored per profile on the
  controller

## Going back to stock

Install an official Google firmware file the same way, from the
Firmware tab. It works on locked and unlocked controllers alike. The
unlock stays, but stock firmware runs fine with it.

## Troubleshooting

| Symptom | What to do |
|---|---|
| Controller not detected in update mode | Different data cable, direct port, no hub; power off fully and repeat the button sequence. On Windows, if you unlocked with stadia-fuse-tool or Zadig, uninstall the WinUSB driver it left behind (see above) |
| App says the controller is locked | Unlock first (step 1), or install an official stock image |
| Name still `SP` after unlock | Re-enter update mode and run the unlock again; on Windows, ignore the cached Device Manager name |
| Buttons mixed up / no rumble over Bluetooth | Delete the pairing on the host and pair again |
| Controller seems dead after a failed flash | Enter update mode by hand and install a known-good image; update mode does not depend on the installed firmware |
| Controller will not power off | Hold **Stadia** up to 10 seconds with the cable unplugged |


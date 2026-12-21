# Installing firmware

How to unlock a Stadia Controller once and install Stadia+ firmware from
the desktop app.

## Before you start

Read this part. It is short and it matters.

- **The unlock is permanent.** Custom firmware only runs after the
  `FIELD_RETURN` eFuse inside the controller is burned. That disables
  secure boot forever and enables debug access. No firmware, reset or
  tool can undo it. You can always go back to stock firmware, but the
  fuse stays burned.
- **Only your own controller.** Do not unlock a controller that is not
  yours, is under warranty, or belongs to an employer. The warranty is
  gone after this.
- **Check the serial number.** Controllers whose serial starts with
  `91`–`94` are engineering samples and are not supported. The unlock
  tools refuse them; do not try to work around that.
- **Bricking is possible.** Interrupting power or the cable while flash
  is being written, or flashing a wrong image, can leave the controller
  unusable. There is no backup of the original firmware and no
  guaranteed recovery. Recovery usually works because update mode lives
  in the chip's BootROM, independent of the installed firmware — but
  "usually" is the honest word.
- **Prepare:** charge the controller (30 minutes is a good rule), use a
  USB-C data cable, plug directly into the computer without a hub.

Official Google-signed stock firmware does not need the unlock. If you
only want to reinstall stock, skip to [Install](#2-install-the-firmware).

## 1. Unlock (one time)

Stadia+ detects whether a controller is locked, but it does not burn
fuses itself. Use one of the community tools:

| Your system | Tool | Notes |
|---|---|---|
| Windows | [wxl0055/stadia-fuse-tool](https://github.com/wxl0055/stadia-fuse-tool) | Native Windows tool. May install a self-signed certificate into the trusted root store to bind the WinUSB driver — the tool explains this before doing it. The executable is unsigned, so SmartScreen may warn. |
| Windows | [nihong2077/stadia-hab-unlock](https://github.com/nihong2077/stadia-hab-unlock) | Runs a small Linux VM in VirtualBox and unlocks from there. No driver replacement on the host. Needs VirtualBox 7.x and does not work inside another VM or remote desktop. |
| Linux | [TommyLiu06/Stadia-Xbox-Firmware](https://github.com/TommyLiu06/Stadia-Xbox-Firmware) | Linux scripts using hidraw, needs sudo. |

All of them work the same way: you put the controller into update mode
(below), confirm the irreversible step by typing `REOPEN` or accepting
the warning, and the tool sends one payload that burns the fuse. The
controller restarts back into update mode with a new name:

- `SP Blank RT Family` — locked, secure boot on
- `FR Blank RT Family` — unlocked, ready for custom firmware

Both appear as USB device `1FC9:0135`. If the name is already `FR`,
the controller is unlocked and you never need to do this again. On
Windows the name in Device Manager can be cached — trust what the tool
or the Stadia+ desktop app reports, not the cached name.

If the payload does not take and the name stays `SP`, re-enter update
mode and try again. A failed attempt does not normally damage anything.

## Entering update mode

Update mode (SDP, the chip BootROM's download protocol) works no matter
what firmware is installed, which is also why it is the recovery path.

1. Unplug the USB cable. If the controller is on, hold the **Stadia**
   button (center) for about 4 seconds to power it off.
2. Hold **Options** (the `···` button, left of the D-pad) while plugging
   the USB-C cable back in, then release Options. The status light
   stays off.
3. Press **Options + Assistant + A + Y** together for about a second.

The controller now shows up as `SP Blank RT Family` or
`FR Blank RT Family` (`1FC9:0135`). It stays in update mode until power
is removed; unplugging and replugging the cable does not leave it.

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

1. Open the **Firmware** tab. It shows what the app sees: custom
   firmware over USB/Bluetooth, update mode locked or unlocked,
   flashloader ready, stock firmware, or no controller.
2. Choose an image: **Choose .bin file**, or one of the bundled
   releases. The app validates the image before writing — size, format,
   partition and SHA-256 — and shows a report. If you downloaded an
   image from somewhere else, compare its SHA-256 with the value the
   author published. A hash proves the file is intact, not that it is
   safe; only flash images from sources you trust.
3. Press **Install firmware** and confirm. Keep the cable connected
   until it finishes.
4. What happens next depends on the current state:
   - Stadia+ firmware over USB: the app switches the controller into
     update mode itself and continues automatically.
   - Stock or unknown firmware: the app waits while you enter update
     mode by hand (steps above).
   - Locked controller (`SP Blank`) with a custom image: the app stops
     and explains that the unlock has to happen first. Official stock
     images are allowed on a locked controller.
5. Progress is shown step by step: waiting for update mode, loading the
   flashloader, detecting the flash chip, erasing and writing, restart.
   Afterwards the app reconnects over USB and verifies the controller.
   If it cannot reconnect by itself, replug the cable and press
   **Connect**.

## 3. After installing

- **Delete the old Bluetooth pairing** on every host and pair again.
  Hosts cache the old profile; with a stale pairing, buttons can be
  mixed up and rumble may not work.
- Check buttons, sticks, triggers and both rumble motors, wired and
  over Bluetooth. The desktop Input tab shows live input and the
  observed report rate.
- USB and Bluetooth connected at the same time appear as two
  controllers. That is normal.
- Pick your profile and tuning in the app, or with
  [hotkeys](hotkeys.md). Settings are stored per profile on the
  controller.

## Going back to stock

Install an official Google-signed stock image the same way, from the
Firmware tab. It works on locked and unlocked controllers alike. The
fuse, if burned, stays burned — stock firmware runs fine with it.

Note that Google's own Bluetooth-mode conversion tool closed at the end
of 2025, so there is no official path anymore; the steps above are the
community replacement.

## Troubleshooting

| Symptom | What to do |
|---|---|
| Controller not detected in update mode | Different data cable, direct port, no hub; power off fully and repeat the button sequence |
| App says the controller is locked | Burn the fuse first (step 1), or install an official stock image |
| Name still `SP` after unlock | Re-enter update mode and run the unlock again; on Windows, ignore the cached Device Manager name |
| Buttons mixed up / no rumble over Bluetooth | Delete the pairing on the host and pair again |
| Controller seems dead after a failed flash | Enter update mode by hand and install a known-good image; update mode does not depend on the installed firmware |
| Controller will not power off | Hold **Stadia** up to 10 seconds with the cable unplugged |

## Credits

The unlock payload is Thomas Hebb's
[nxp-sdp-overrun](https://codeberg.org/tchebb/nxp-sdp-overrun); the
flashing process was documented by
[GaryOderNichts](https://github.com/GaryOderNichts/StadiaController).
Unlock tools: [wxl0055](https://github.com/wxl0055/stadia-fuse-tool),
[nihong2077](https://github.com/nihong2077/stadia-hab-unlock),
[TommyLiu06](https://github.com/TommyLiu06/Stadia-Xbox-Firmware).
Each tool keeps its own license — check it before redistributing.

# Installing firmware

How to unlock a Stadia Controller once and install Stadia+ firmware from
the desktop or web app.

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
- **Prepare:** charge the controller (30 minutes is a good rule; the
  apps refuse to start flashing below 10% when the level is readable,
  and unlocking wants at least 30%), use a USB-C data cable, plug
  directly into the computer without a hub

Official Google firmware does not need the unlock — to reinstall
stock, skip to [Install](#2-install-the-firmware).

## 1. Unlock (one time)

Checking whether a controller is locked works everywhere — desktop,
Android and web all show it. The unlock itself is a **desktop-only
step**, and no Stadia+ app does it itself yet: the desktop app runs
the checks and guides you, and the bundled `nxp-sdp-overrun` tool
([tools/nxp-sdp-overrun](../tools/nxp-sdp-overrun)) on a Windows or
Linux computer does the actual unlock. Android and web only check the
state and point you to a computer.

Do it in this order, and do not skip the checks — they keep an
engineering sample or a half-charged controller away from an
irreversible step, and the result check is how you know the unlock
actually took:

1. **Check** — in any Stadia+ app, the checks below must pass first
2. **Unlock** — on a desktop computer, with the bundled tool (below)
3. **Check the result** — in any Stadia+ app, only `FR Blank` in
   update mode confirms it worked

The unlock tool in step 2 is
[nxp-sdp-overrun](https://codeberg.org/tchebb/nxp-sdp-overrun) by
Thomas Hebb (tchebb), bundled in this repository under GPL-3.0-only;
the fallback tools are third-party projects. Use all of them at your
own risk, the same as everything else on this page.

### Step 1 — check in the app

Put the controller into update mode ([below](#entering-update-mode))
and open the desktop app's **Firmware** tab. It checks the lock state,
the `91`–`94` serial guard and the battery, asks you to confirm you
understand the unlock is irreversible, and shows an unlock guide while
the controller is locked. If any check fails, fix that first and do
not unlock yet. The Android app and the web version show the same
checks under **Bootloader status**.

### Step 2 — unlock on a desktop computer

Once the checks pass, keep the same controller in update mode and do
the unlock on a Windows or Linux computer with the bundled tool
below. If you checked the state on Android or in the web
version, move the controller to the computer now.

On Windows, use WSL. It is much simpler than a virtual machine: no
VirtualBox, no disk image, and no driver is replaced. You install
Ubuntu once, pass the controller into it over USB, and run the Linux
unlock tool there.

1. Install WSL with Ubuntu. In PowerShell as administrator:

   ```powershell
   wsl --install -d Ubuntu
   ```

   Restart if Windows asks, open Ubuntu once, and create the Linux
   user it asks for
2. Install usbipd-win, which passes USB devices into WSL. In
   PowerShell:

   ```powershell
   winget install --interactive --exact dorssel.usbipd-win
   ```
3. Put the controller into update mode ([below](#entering-update-mode)),
   plug it in, and pass it to WSL. In PowerShell as administrator,
   find the controller (`SP Blank RT Family`) in the list, then bind
   and attach it by its bus id:

   ```powershell
   usbipd list
   usbipd bind --busid <busid>
   usbipd attach --wsl --busid <busid>
   ```
4. In Ubuntu, get this repository — the unlock tool is bundled in
   [tools/nxp-sdp-overrun](../tools/nxp-sdp-overrun), so there is no
   separate download — and install its dependencies:

   ```bash
   sudo apt update
   sudo apt install -y curl python3 python3-venv libusb-1.0-0
   curl -L https://github.com/gdlbo/stadia-plus/archive/refs/heads/main.tar.gz | tar xz
   cd stadia-plus-main/tools/nxp-sdp-overrun
   python3 -m venv .venv
   .venv/bin/pip install hidapi keystone-engine
   lsusb | grep 1fc9
   ```

   `lsusb` must show `1fc9:0135` (`SP Blank RT Family`). If it does
   not, the controller is not in update mode or not attached to WSL —
   fix that first, do not run the unlock
5. Run the unlock and confirm by typing `REOPEN` when it asks:

   ```bash
   sudo .venv/bin/python main.py --permanent
   ```

   Success prints that the product string is now
   `FR Blank RT Family`
6. Give the controller back to Windows, then check the result in the
   app (step 3 below):

   ```powershell
   usbipd detach --busid <busid>
   ```

On a Linux computer, skip WSL and usbipd: download this repository's
archive the same way and run the same `nxp-sdp-overrun` commands from
`tools/nxp-sdp-overrun` natively, with sudo. No driver install is
needed.

If WSL is not an option on your Windows machine, there are two
fallbacks. [stadia-fuse-tool](https://github.com/wxl0055/stadia-fuse-tool)
runs natively on Windows 10/11 but needs a one-time WinUSB driver
install for the controller in update mode — the tool has an
**Install USB driver** button (asks for administrator rights;
installing it manually with Zadig also works), and Windows may warn
that the program is unsigned. That driver can later hide the
controller from the Stadia+ app; see the note under
[installing](#2-install-the-firmware).
[stadia-hab-unlock](https://github.com/nihong2077/stadia-hab-unlock)
unlocks from a small Linux virtual machine in VirtualBox 7.x, so no
driver is replaced — only bother with it if neither WSL nor the
driver route works for you.

Whichever way you pick, the result is the same: the controller
restarts into update mode with a new name:

- `SP Blank RT Family` — locked
- `FR Blank RT Family` — unlocked, ready for custom firmware
- Anything else in update mode — lock state unknown; the app will not
  install custom firmware until the state can be read

If the name is already `FR`, the controller is unlocked and you never
need to do this again. On Windows the name in Device Manager can be
outdated — trust what the tool or the Stadia+ app reports.

### Step 3 — check the result in the app

After the tool finishes, come back to Stadia+, reconnect the **same**
controller in update mode (enter it again if the tool powered the
controller off), and press **Check the result** in the desktop
Firmware tab — or **Check status** under **Bootloader status** in the
Android app. It reports one of:

- **Unlock confirmed** — `FR Blank` in update mode. Done; continue to
  [installing the firmware](#2-install-the-firmware) and never unlock
  this controller again
- **Still locked** — still `SP`/`SE Blank`, so the unlock did not
  take. Enter update mode again and retry the desktop unlock step; a failed
  attempt does not normally damage anything, and checking never does
- **Result unknown** — in update mode, but the name matches neither
  family. Power the controller off fully, re-enter update mode, and
  check again; do not install custom firmware on an unknown state
- **Not reconnected in update mode** — no controller found. Reconnect
  it and enter update mode, then check again. A controller running
  stock or custom firmware says nothing about the lock state
- **Different controller** — the serial number is not the one checked
  in step 1, so this result says nothing about that controller.
  Reconnect the original one in update mode and check again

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
artifact) or the [web version](../web/README.md) in Chromium.
Flashing works on Windows and Linux; the controller must be connected
by USB — Bluetooth cannot be used for flashing. In the web version
the flashloader files are not bundled: you pick them from
`firmware/tools/stadiatool/data/` in this repository when the page
asks.

Flashing itself needs no Python and no extra driver. On
Linux, install the udev rule from `desktop/packaging/linux/` first so
the app (or the browser, for the web version) can open the controller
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
   - Stadia+ firmware over USB: the desktop app switches the
     controller into update mode itself and continues automatically;
     the web version asks you to pick the controller again at each
     stage
   - Stock or unknown firmware: the app waits while you enter update
     mode by hand (steps above)
   - Locked controller (`SP Blank`) with a custom image: the app stops
     and explains that the unlock has to happen first. Official stock
     images are allowed on a locked controller
5. Wait for it to finish. Afterwards the app reconnects and checks the
   controller. If it cannot reconnect by itself, replug the cable and
   press **Connect**

## 3. After installing

- **Delete the old Bluetooth pairing** on every host and pair again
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


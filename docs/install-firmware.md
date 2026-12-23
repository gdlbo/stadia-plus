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
step**: the Stadia+ desktop app does it in-process with the bundled
`stadia-unlock` crate ([stadia-unlock](../stadia-unlock)), after the
checks pass and you confirm it is irreversible. Android and web only
check the state and point you to a computer.

Do it in this order, and do not skip the checks — they keep an
engineering sample or a half-charged controller away from an
irreversible step, and the result check is how you know the unlock
actually took:

1. **Check** — in any Stadia+ app, the checks below must pass first
2. **Unlock** — in the desktop app's Firmware tab with the Burn button
   (or the standalone CLI, below)
3. **Check the result** — in any Stadia+ app, only `FR Blank` in
   update mode confirms it worked

The unlock code is a Rust rewrite of
[nxp-sdp-overrun](https://codeberg.org/tchebb/nxp-sdp-overrun) by
Thomas Hebb (tchebb), bundled in this repository as `stadia-unlock`;
the fallback tools are third-party projects. Use all of them at your
own risk, the same as everything else on this page.

### Step 1 — check in the app

Put the controller into update mode ([below](#entering-update-mode))
and open the desktop app's **Firmware** tab. It checks the lock state,
the `91`–`94` serial guard and the battery, asks you to confirm you
understand the unlock is irreversible, and offers the Burn button
while the controller is locked. If any check fails, fix that first and do
not unlock yet. The Android app and the web version show the same
checks under **Bootloader status**.

### Step 2 — unlock in the desktop app

Once the checks pass, keep the same controller plugged in and in
update mode ([below](#entering-update-mode)), then in the desktop
app's **Firmware** tab:

1. Tick **I understand: the unlock is one-time and irreversible**
2. Press **Burn FIELD_RETURN eFuse (permanent)**

The app sends the exploit payload over USB HID, the controller burns
the fuse and restarts into update mode. The button stays disabled
until every check passes. Nothing else is required on Windows or
Linux — no WSL, no Python, no driver install.

#### Standalone command line

The same code also builds as a standalone tool. Download the
`stadia-unlock-windows-x64` or `stadia-unlock-linux-x64` artifact
from the [Actions tab](https://github.com/gdlbo/stadia-plus/actions),
or build it from source with Rust and Cargo from the repository root:

```sh
cd stadia-unlock
cargo build --locked --release
sudo ./target/release/stadia-unlock --permanent
```

Type `REOPEN` when it asks. On Linux, either run it with `sudo` as
above or install the udev rule from `desktop/packaging/linux/`. On
Windows, run it from an elevated terminal. Use `-w FILE` to write the
payload to a file instead of sending it (see
[stadia-unlock/README.md](../stadia-unlock/README.md)).

#### Fallback tools

If neither the desktop app nor the standalone tool works on your
machine, there are two third-party fallbacks.
[stadia-fuse-tool](https://github.com/wxl0055/stadia-fuse-tool)
runs natively on Windows 10/11 but needs a one-time WinUSB driver
install for the controller in update mode — the tool has an
**Install USB driver** button (asks for administrator rights;
installing it manually with Zadig also works), and Windows may warn
that the program is unsigned. That driver can later hide the
controller from the Stadia+ app; see the note under
[installing](#2-install-the-firmware).
[stadia-hab-unlock](https://github.com/nihong2077/stadia-hab-unlock)
unlocks from a small Linux virtual machine in VirtualBox 7.x, so no
driver is replaced — only bother with it if neither the desktop app
nor the driver route works for you.

Whichever way you pick, the result is the same: the controller
restarts into update mode with a new name:

- `SP Blank RT Family` — locked
- `FR Blank RT Family` — unlocked, ready for custom firmware
- Anything else in update mode — lock state unknown; the app will not
  install custom firmware until the state can be read

If the name is already `FR`, the controller is unlocked and you never
need to do this again. On Windows the name in Device Manager can be
outdated — trust what the Stadia+ app reports.

### Step 3 — check the result in the app

After the burn finishes, come back to Stadia+, reconnect the **same**
controller in update mode (enter it again if the burn powered the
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


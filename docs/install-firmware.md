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

Checking the fuse state works everywhere — desktop, Android and web
all show whether a controller is locked. Burning the fuse is a
**desktop-only step**, and no Stadia+ app does it itself yet: the
desktop app runs the checks and guides you, a third-party tool on a
Windows or Linux computer does the actual unlock, and the Android app
and the web version only check the state and point you to a computer.
The whole unlock is one sequence, in this order:

1. **Check** — in any Stadia+ app, the checks below must pass first
2. **Desktop computer** — burn the fuse with a third-party tool (below)
3. **Check the result** — in any Stadia+ app, only `FR Blank` in
   update mode confirms it worked

Do not skip step 1 or 3: the checks keep an engineering sample or a
half-charged controller away from an irreversible step, and the
result check is how you know the unlock actually took before you try
to install custom firmware. The tools in step 2 are third-party
projects, not part of Stadia+; use them at your own risk, the same as
everything else on this page.

### Step 1 — check in the app

Put the controller into update mode ([below](#entering-update-mode))
and open the desktop app's **Firmware** tab. It runs the checks around
the unlock — update mode, locked/unlocked/unknown state, the `91`–`94`
serial guard, battery, and confirming you understand the unlock is
irreversible — and shows an unlock guide while the controller is
locked or its state is unknown. If any check fails, fix that first and
do not burn the fuse yet. The Android app and the web version show
the same checks (**Bootloader status** / **Check status** re-reads
the controller); they cover steps 1 and 3 only. For step 2 they send
you to a computer — neither Android nor web burns the fuse, and
neither does the desktop app itself.

### Step 2 — burn the fuse on a desktop computer

Once the checks pass, keep the same controller in update mode and do
the unlock on a Windows or Linux computer with one of the third-party
tools below. This step exists only on desktop, and it is not built
into the Stadia+ desktop app: the app checks and guides (its guide
shows the link to this page with a **Copy guide link** button), the
tool burns the fuse. If you checked the state on Android or in the
web version, move the controller to the computer now — those versions
cannot burn the fuse.

No WSL is needed for any of this. What you need depends on the tool:

| Your system | Tool | What it needs |
|---|---|---|
| Windows | [stadia-fuse-tool](https://github.com/wxl0055/stadia-fuse-tool) | Windows 10/11. One-time install of a WinUSB driver for the controller in update mode — the tool has an **Install USB driver** button (asks for administrator rights; installing it manually with Zadig also works). Windows may warn that the program is unsigned |
| Windows | [stadia-hab-unlock](https://github.com/nihong2077/stadia-hab-unlock) | VirtualBox 7.x. Unlocks from a small Linux virtual machine, so no driver is replaced |
| Linux | [Stadia-Xbox-Firmware](https://github.com/TommyLiu06/Stadia-Xbox-Firmware) | Linux scripts, needs sudo. No driver install |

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

### Step 3 — check the result in the app

After the tool finishes, come back to Stadia+, reconnect the **same**
controller in update mode (enter it again if the tool powered the
controller off), and press **Check the result** in the desktop
Firmware tab — or **Check status** under **Bootloader status** in the
Android app. The app re-reads the controller on the spot and reports
one of:

- **Unlock confirmed** — `FR Blank` in update mode. Done; continue to
  [installing the firmware](#2-install-the-firmware) and never unlock
  this controller again
- **Still locked** — still `SP`/`SE Blank`, so the unlock did not
  take. Enter update mode again and retry the desktop unlock step; a failed
  attempt does not normally damage anything, and checking never does
- **Result unknown** — in update mode, but the name matches neither
  family. Power the controller off fully, re-enter update mode, and
  check again; do not install custom firmware on an unknown state
- **Not reconnected in update mode** — no controller found in SDP
  Reconnect it and enter update mode, then check again. A controller
  running stock or custom firmware says nothing about the fuse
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

Flashing itself needs no WSL, no Python and no extra driver: the app
talks to the controller in update mode as a plain USB device, the way
Windows and Linux already see it. On Linux, install the udev rule from
`desktop/packaging/linux/` first so the app can open the controller
without root; the web version needs the same rule for hidraw.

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
     stage, because the browser requires a click for each new USB
     device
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


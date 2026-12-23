# Hotkeys

Button names match the labels printed on the controller: **Options** is `···` (left of the D-pad), **Menu** is `≡`, **Assistant** and **Capture** are the two small buttons below the sticks, and **Stadia** is the center button.

## Switching profiles

Stadia+ firmware only.

1. Tap **Assistant**, then press and hold it for 3 seconds. The LED blinks amber and game input is muted while you choose
2. Within 15 seconds, press one button (**Stadia** or **Capture** cancels):

| Button | Profile |
|---|---|
| **X** | Xbox |
| **Y** | Switch Pro |
| **B** | Stadia Classic |
| **A** | Stadia BLE |
| **D-pad Right + B** | DualSense |

Picking the profile you are already in reconnects Bluetooth to the known host instead of switching. Your choice is saved on the controller and survives power-off, with separate tuning and Bluetooth pairings per profile.

To check the active profile without switching, hold **Assistant** for 1 second (no tap before it):

| Profile | LED |
|---|---|
| Switch Pro | 1 amber blink |
| Xbox | 2 amber blinks |
| Stadia Classic | 1 white blink |
| Stadia BLE | 2 white blinks |
| DualSense | 3 amber blinks |

## Everyday combinations

| Combination | Action | Firmware |
|---|---|---|
| Hold **Stadia** until it vibrates | Power on | Both |
| Hold **Stadia** 4 s | Power off | Both |
| **Stadia** | Wake from idle sleep | Stadia+ |
| **Assistant** ×3 (quick taps) | Disconnect Bluetooth while keeping pairing | Stadia+ |
| **Stadia + Y** | Forget the current profile's pairing and enter pairing mode | Stadia+ |
| **Y + Stadia** (2 s) | Bluetooth pairing mode (amber blink) | Stock |
| **Assistant + D-pad Up/Down** | Adjust LED brightness (5 levels) | Stadia+ |
| **Assistant + D-pad Left/Right** | Previous/next Bluetooth host slot (1–4) for the current profile | Stadia+ |
| **Assistant + Capture + Stadia** (1 s) | Calibrate stick centers | Stadia+ |
| **Assistant + Capture** (6 s) | Factory reset (erases pairings) | Stock |
| **Assistant + Options + Menu** (5 s) | Power off | Stadia+ |
| **Capture + Options + Menu** (2 s) | Toggle tournament lock (blocks profile switches, tuning, calibration, turbo, macros, audio vibration, and option changes until toggled off) | Stadia+ |
| Unplug USB, hold **Stadia** 10 s | Hard reset a frozen controller | Stock |

Notes on look-alikes and app-only settings:

- **Stadia + Y** forgets the pairing on Stadia+, whereas on stock firmware it only starts pairing
- Stadia+ has no factory-reset hotkey — reset from any companion app
- Button remapping (16 buttons, Assistant excluded) and turbo are app-only; Assistant and Stadia gestures continue to work even if you remap Stadia

## Macros and audio vibration

Set up in the desktop or web app under Tuning.

- **Macros**: 4 slots of up to 32 steps (buttons, sticks, triggers; up to 30 s per slot). Press the slot's trigger buttons together to play (LED blinks purple while running); any other input cancels playback right away. Stadia and Assistant cannot be used in a trigger or step. Each slot saves with its own **Save macro** button, separately from Tuning **Save**
- **Audio vibration**: off by default. Uses bass from USB headphone audio to drive vibration while the game sends no vibration of its own; game vibration always takes priority. Disabled in DualSense mode

## Host slots

Each profile stores up to four Bluetooth hosts, one per slot. Switch with **Assistant + D-pad Left/Right**: the LED blinks white 1–4 times to show the slot number, then holds amber briefly if that slot already has a saved host. Switching reconnects Bluetooth to that slot's host without affecting USB.

To pair a new device, pick an empty slot and pair normally. Occupied slots ignore new pairing attempts until cleared with **Stadia + Y** while that slot is selected. Slots are independent per profile (Switch Pro slot 2 and Xbox slot 2 are separate).

## Update mode (flashing and recovery)

Works regardless of what firmware is installed, including stock or broken builds:

1. Unplug USB. If the controller is on, hold **Stadia** for ~4 seconds to power it off
2. Hold **Options** (`···`) while plugging USB-C back in, then release. The status light stays off
3. Press **Options + Assistant + A + Y** together for about a second

The controller appears as `SP Blank RT Family` (locked) or `FR Blank RT Family` (unlocked). Full flashing guide: [Installing firmware](install-firmware.md).

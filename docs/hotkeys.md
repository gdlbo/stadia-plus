# Hotkeys

Button names follow the labels printed on the controller:
**Options** is the `···` button left of the D-pad, **Menu** is `≡`,
**Assistant** and **Capture** are the two small buttons below the
sticks, **Stadia** is the center button.

## Switching profiles

Stadia+ firmware only

1. Tap **Assistant**, then press and hold it for 3 seconds. The LED
   blinks amber and input to the game is muted while you choose
2. Press one button:

   | Button | Profile |
   |---|---|
   | **X** | Xbox |
   | **Y** | Switch Pro |
   | **B** | Stadia Classic |
   | **A** | Stadia BLE |
   | **D-pad Right + B** | DualSense |

You have 15 seconds to choose; **Stadia** or **Capture** cancels.
Choosing the profile you are already in reconnects Bluetooth to the
known host instead of switching. The choice is stored on the
controller and survives power-off, and each profile keeps its own
tuning and pairing.

Hold **Assistant** for 1 second — a single press and hold, with no
tap before it — to see the current profile as LED blinks:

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
| Hold **Stadia** 4 seconds | Power off | Both |
| **Stadia** | Wake from idle sleep | Stadia+ |
| **Assistant** ×3 (quick taps) | Disconnect Bluetooth, pairing is kept | Stadia+ |
| **Stadia + Y** | Forget the current profile's pairing, become discoverable for a new host | Stadia+ |
| **Y + Stadia**, 2 seconds | Bluetooth pairing mode, LED blinks amber | Stock |
| **Assistant + D-pad Up/Down** | LED brightness, 5 levels | Stadia+ |
| **Assistant + D-pad Left/Right** | Previous/next host slot (1–4) for the current profile | Stadia+ |
| **Assistant + Capture + Stadia**, 1 second | Calibrate stick centers | Stadia+ |
| **Assistant + Capture**, 6 seconds | Factory reset — pairings are erased | Stock |
| **Assistant + Options + Menu**, 5 seconds | Power off | Stadia+ |
| **Capture + Options + Menu**, 2 seconds | Toggle tournament lock; profile, tuning and turbo stay locked until the same chord | Stadia+ |
| Unplug USB, hold **Stadia** 10 seconds | Hard reset of a frozen controller | Stock |

Watch the two look-alikes: **Stadia + Y** forgets the pairing on
Stadia+ but only starts pairing on stock, and there is no
factory-reset hotkey on Stadia+ — resetting is done from the apps.
Remap and turbo are app-only too, and the Assistant and Stadia
gestures keep working even if you remap those buttons.

## Macros and audio vibration

Stadia+ firmware only, set up in the desktop or web app under Tuning.
Both are new and have not been verified on hardware yet.

Four macro slots hold up to 32 steps each: buttons, stick and trigger
positions, and a duration per step. Pressing the slot's trigger buttons
together plays the macro; the light blinks purple while it runs. Any
other button, stick or trigger input cancels playback at once. Stadia
and Assistant cannot be part of a macro, because their chords belong to
the gestures above. Save macro writes a slot to the controller at
once, apart from the tuning Save; macros are meant to be stored on
the controller and survive power-off, but that has not been verified
on hardware yet.

Audio vibration (Tuning, off by default) drives the motors from the
bass of the USB headphone audio while the game sends no vibration of
its own. It does not run in DualSense mode, where the audio stream
already carries haptics, and host vibration always takes over. The
audio tap has not been verified on hardware yet.

## Update mode (flashing and recovery)

Works with any firmware installed, including stock and broken builds:

1. Unplug USB. If the controller is on, hold **Stadia** about
   4 seconds to power it off
2. Hold **Options** (`···`) while plugging USB-C back in, then release.
   The status light stays off
3. Press **Options + Assistant + A + Y** together for about a second

The controller appears as `SP Blank RT Family` (locked) or
`FR Blank RT Family` (unlocked). Full guide:
[Installing firmware](install-firmware.md).

## Host slots

New and not yet verified on hardware: the behaviour below is what the
firmware is written to do, not a tested promise. If a slot misbehaves,
slot 1 is the pairing you already have.

Each profile keeps four host slots, switched with **Assistant + D-pad
Left/Right**. The LED blinks white as many times as the slot number,
then stays amber for a moment if the slot already has a host. Switching
disconnects Bluetooth and reconnects to that slot's host; USB is not
affected.

Slot 1 is the pairing you already have: same Bluetooth address, same
behaviour as before host slots existed. Slots 2–4 are separate
Bluetooth identities, so pair each host once while its slot is
selected and it will reconnect to that slot on its own. An occupied
slot does not accept a new pairing — hold **Stadia + Y** in that slot
to forget its host first, then pair the new one.

Slots are per profile: Switch slot 2 and Xbox slot 2 are different
hosts. A host paired before host slots existed may show up as an
occupied slot 2–4; it still works in slot 1, and resetting that slot
only frees the slot, not the slot-1 pairing. The selection and the
per-slot pairings are stored on the controller in their own record;
an old or damaged record reads as slot 1 everywhere and leaves the
existing pairings untouched — that migration path is also unverified
on hardware.

# Hotkeys

Button combinations on the controller. The first table is Stadia+
firmware; stock combinations that still matter are listed separately,
because some of them changed meaning.

Button names follow the labels printed on the controller:
**Options** is the `···` button left of the D-pad, **Menu** is `≡`,
**Assistant** and **Capture** are the two small buttons below the
sticks, **Stadia** is the center button.

## Stadia+ firmware

### Switching profiles

1. Tap **Assistant**, then press and hold **Assistant** for 3 seconds.
   The LED blinks amber and input to the game is muted while you choose.
2. Press one button:

   | Button | Profile |
   |---|---|
   | **X** | Xbox |
   | **Y** | Switch Pro |
   | **B** | Stadia Classic |
   | **A** | Stadia BLE |
   | **D-pad Right + B** | DualSense |

You have 15 seconds to choose. **Stadia** or **Capture** cancels.
Choosing the profile you are already in reconnects Bluetooth to the
known host instead of switching. The profile is stored on the
controller and survives power-off; each profile keeps its own tuning
and pairing.

Hold **Assistant** for 1 second (without the tap before it) to see the
current profile as LED blinks:

| Profile | LED |
|---|---|
| Switch Pro | 1 amber blink |
| Xbox | 2 amber blinks |
| Stadia Classic | 1 white blink |
| Stadia BLE | 2 white blinks |
| DualSense | 3 amber blinks |

### Everyday combinations

| Combination | Action |
|---|---|
| **Assistant** ×3 (quick taps) | Disconnect Bluetooth, pairing is kept |
| **Stadia + Y** | Forget the current profile's pairing and become discoverable for a new host |
| **Assistant + D-pad Up/Down** | LED brightness, 5 levels |
| **Assistant + Capture + Stadia**, 1 second | Calibrate stick centers |
| **Assistant + Options + Menu**, 5 seconds | Power off |
| **Stadia** | Wake from idle sleep |

Note the difference from stock firmware: **Stadia + Y** here forgets the
pairing immediately, and **Assistant + Capture + Stadia** is stick
calibration, not a factory reset. There is no factory-reset hotkey in
Stadia+; resetting settings is done from the apps.

Remapping, turbo and resetting tuning to defaults are app operations —
there are no hotkeys for them. The Assistant and Stadia gestures above
keep working even if you remap those buttons.

Polling rate also has no hotkey: it is fixed per profile
(1000 Hz USB, 250 Hz in Switch mode — see the
[root README](../README.md#polling-rates)).

## Update mode (flashing and recovery)

Works with any firmware installed, including stock and broken builds:

1. Unplug USB. If the controller is on, hold **Stadia** about
   4 seconds to power it off.
2. Hold **Options** (`···`) while plugging USB-C back in, then release.
   The status light stays off.
3. Press **Options + Assistant + A + Y** together for about a second.

The controller appears as `SP Blank RT Family` (locked) or
`FR Blank RT Family` (unlocked), USB `1FC9:0135`. Full guide:
[Installing firmware](install-firmware.md).

## Stock Google firmware

For reference, on the original Google firmware:

| Combination | Action |
|---|---|
| Hold **Stadia** until it vibrates | Power on |
| Hold **Stadia** 4 seconds | Power off |
| **Y + Stadia**, 2 seconds | Bluetooth pairing mode, LED blinks amber |
| **Assistant + Capture**, 6 seconds | Factory reset — pairings are erased |
| Unplug USB, hold **Stadia** 10 seconds | Hard reset of a frozen controller |

Assistant and Capture do nothing by themselves on stock Bluetooth
firmware; hosts like Steam Input can remap them.

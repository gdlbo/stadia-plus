# Features

What Stadia+ adds to a Google Stadia Controller, across the custom firmware and companion apps.

## Profiles

All five profiles work wired over USB and wirelessly over Bluetooth, with rumble on both using the controller's two rumble motors (heavy left, light right). Each profile stores its own button remap, stick and trigger tuning, and Bluetooth pairing right on the controller.

Wireless settings work on **Xbox** and **Stadia BLE**; on the other three profiles, plug in USB to change settings.

| Profile | Bluetooth | Wireless settings | USB headset audio | Notes |
|---|---|---|---|---|
| **Switch Pro** | Classic | USB only | No | Works on Nintendo Switch including OLED (tested on Switch OLED, recognized as an original Pro Controller); 250 Hz over USB |
| **Xbox** | BLE | Yes | Yes | Standard Xbox controller over USB and Bluetooth; supports USB headset audio and wireless settings |
| **Stadia Classic** | Classic | USB only | Yes | Shows up as "Stadia Controller" for PCs, TVs, and adapters that expect classic Bluetooth gamepads |
| **Stadia BLE** | BLE | Yes | Yes | Shows up as "Stadia BLE" like Google's official Bluetooth mode; lower power and supports wireless settings |
| **DualSense** | Classic | USB only | Yes | Basic DualSense only — no gyro, touchpad, or adaptive triggers because the Stadia hardware does not have them |

**Stadia Classic or Stadia BLE?** Over USB they behave identically, including headset audio. Choose Classic if a PC, TV, or Bluetooth adapter has trouble with BLE; choose BLE for lower power draw and wireless configuration. Each profile stores its own pairing, so re-pair after switching.

## Polling rates

Polling rates are fixed per profile to match what each host accepts reliably. There is no polling-rate setting.

| Connection | Rate |
|---|---|
| USB (Xbox, Stadia Classic, Stadia BLE, DualSense) | 1000 Hz (1 ms) |
| USB (Switch Pro) | 250 Hz (4 ms) |
| Bluetooth LE | Up to 7.5 ms (~133 Hz) |
| Bluetooth Classic | Up to 8 ms (125 Hz), or 15 ms (~67 Hz) in Switch Pro mode |

## Customization and tuning

Changes apply immediately and are stored per profile on the controller when you save.

- **Sticks**: separate left and right deadzones (0–40%), round or per-axis deadzone shape, response curves (Linear, Precision, Fast), edge zone (outer deadzone), anti-deadzone, axis inversion, stick swap, plus step-by-step center calibration (fixes drift) and full-range calibration
- **Triggers**: trigger start (deadzone), trigger full press (lower it for a hair trigger), and digital click point for games that read triggers as buttons
- **Buttons & D-pad**: remap 16 physical buttons per profile (duplicates allowed; Assistant stays reserved for controller gestures), quick **Swap A / B** and **Swap X / Y** shortcuts, per-button turbo (2–30 presses/s), and D-pad opposite-direction handling (SOCD: off, neutral, last input, or up priority)
- **Light, vibration & power**: 5-level LED brightness shared across profiles (shows battery charge while plugged in), rumble strength with separate left and right motor test buttons, idle sleep timers (disconnected and idle while connected), low-battery warning (short vibrations and amber flashes at 15% and 5%), tournament lock (`Capture + Options + Menu` for 2 s, or toggled in the apps, blocking profile switches, tuning, calibration, turbo, macros, and audio vibration), and an optional debug console toggle for troubleshooting
- **Profile sharing**: export and import a profile's settings as a short code (desktop, Android via clipboard, and web), or copy settings from one profile to another (desktop)
- **Macros**: 4 slots of up to 32 steps (buttons, sticks, triggers, duration; up to 30 s per slot), triggered by a button combo and cancelled by any other input (Stadia and Assistant excluded); edited in the desktop, Android, and web apps
- **Multi-host Bluetooth slots**: up to 4 saved Bluetooth devices per profile, switched on the controller with `Assistant + D-pad Left/Right` (see [Hotkeys](hotkeys.md#host-slots))
- **Audio vibration**: optional rumble driven by bass in USB headphone audio when a game is not sending its own rumble (disabled in DualSense mode)

## Testing and diagnostics

- **Live input tester**: interactive Stadia controller diagram showing buttons, sticks, and triggers in real time, plus observed input rate / report latency (desktop, Android, and web — the web page also works as a standalone input tester in browsers without WebHID)
- **Stick response preview**: desktop lets you preview stick and trigger adjustments live (showing controller position, preview position, and movement range) before changing settings on the pad; web shows live stick, curve, and trigger preview diagrams
- **Diagnostics**: stick drift measurement, firmware/battery/calibration/pairing details, copyable activity log, and controller host packet log
- **Bootloader lock check**: check whether a controller is locked (`SP`/`SE Blank`) or unlocked (`FR Blank`) before flashing (desktop, Android, web)

## Companion apps

| Feature | [Desktop](../desktop/README.md) (Windows, Linux) | [Android](../android/README.md) | [Web](../web/README.md) (Chrome/Edge on PC) |
|---|---|---|---|
| Connection | USB, Bluetooth | USB, Bluetooth | USB only |
| Switch profiles | Yes | Yes | Yes |
| Basic tuning & remap | Yes | Yes | Yes |
| Extended tuning (per-stick, edge/anti-deadzone, turbo, share codes) | Yes | Yes | Yes |
| D-pad SOCD & tournament lock toggle | Yes | Yes | Yes |
| Macro editor | Yes | Yes | Yes |
| Live input tester & drift/latency checks | Yes | Yes | Yes |
| Check bootloader lock status | Yes | Yes | Yes |
| Unlock controller | Yes | No | No |
| Flash firmware over USB | Yes | Yes | Yes |

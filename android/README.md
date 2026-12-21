# Android app

Native Android app built with Slint and Rust. The mobile UI follows Material 3 Expressive with the neutral palette shared with the desktop app: solid tonal surfaces, a docked navigation bar with three destinations (Controller, Tuning, Test), expressive shape morphing on buttons and selection, and calm standard layouts elsewhere. The app bar carries a connection pill and a settings button; settings (theme, language, activity log, about) open in a bottom sheet.

The interface is localized in English and Russian. The language follows the Android per-app or system locale and can be switched in settings. UI strings use Slint `@tr` with bundled catalogs in `rust/locales/`; Rust-side messages go through `src/i18n.rs`. The theme follows the system night mode unless set to Light or Dark. On Android 12+ the settings sheet can switch the accent between the Stadia coral and the Material You system accent (`MainActivity.publishDynamicColors` pushes the palette to `M3Theme.system-accents`). Discrete sliders show stop indicators and a value bubble, and sliders, segmented groups and the navigation bar play haptic ticks through `MainActivity.haptic` (`M3Haptics` global). A morphing loading indicator appears in the app bar while a BLE operation runs.

## Features

- Connect to the controller over USB HID or Bluetooth Low Energy.
- Select Switch Pro, Xbox, Stadia Classic, Stadia BLE, and DualSense profiles.
- Read firmware, battery, stick calibration, tuning, and NVM diagnostics.
- Calibrate sticks and run left/right rumble tests when supported by firmware.
- Adjust LED brightness, stick deadzone and response curve, trigger range, rumble strength, and idle timers.
- Edit all 17 physical button mappings for the selected profile; a save bar appears while changes are not yet written to flash.
- Preview live Android gamepad input on the controller illustration and compare raw input with tuned stick and trigger values.
- Factory reset and enter NXP Serial Download Protocol mode, each behind a confirmation dialog.

Controller input testing uses Android gamepad motion and key events while the app is active. USB and BLE configuration use the controller's vendor settings protocol.

## Project layout

```text
android/
├── app/                 Android application and Java USB/gamepad event bridge
└── rust/
    ├── src/lib.rs       Rust BLE, protocol, and UI event handling
    ├── src/i18n.rs      Runtime translations for Rust-side messages
    ├── locales/         English and Russian gettext catalogs
    ├── ui/app.slint     Mobile application views
    ├── ui/theme.slint   Material 3 Expressive tokens
    └── ui/components/   Navigation bar, buttons, sliders, dialogs, controller artwork
```

## Requirements

- JDK 17
- Android SDK platform 36 and Build Tools 36.0.0
- Android NDK `29.0.14206865`
- Rust with the `aarch64-linux-android` and `armv7-linux-androideabi` targets and `cargo-ndk`
- Gradle 8.7

Install the Rust Android target and `cargo-ndk` once:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi
cargo install cargo-ndk --locked
```

Set `ANDROID_HOME` to the Android SDK directory. The Gradle build selects NDK `29.0.14206865` and builds the Rust library before packaging the APK.

## Build

From this directory:

```sh
gradle --no-daemon assembleDebug
gradle --no-daemon assembleRelease -PrustProfile=release
```

The build produces arm64, ARMv7, and universal APKs. The release APKs are minified, resource-shrunk, and signed with the standard debug keystore for CI installation.

## Release build size

The Rust release library uses Cargo's size-oriented profile with `opt-level = "z"`, thin LTO, one codegen unit, symbol stripping, and abort-on-panic. CI also builds the Rust crate in debug mode to validate that profile. Release APKs use R8 minification and resource shrinking. CI signs them with the standard debug keystore, while production signing credentials remain outside this repository.

## Android behavior

- Android 12 and later request Bluetooth scan and connect permissions at runtime. Android 8–11 request fine location for BLE scanning.
- USB configuration requires the Android USB permission prompt. If the first connection attempt requests permission, tap Connect over USB again after granting it.
- A bonded controller address is tried before BLE scanning. If Android already owns the controller connection as a system HID gamepad, disconnect or forget that device in Bluetooth settings before retrying GATT configuration.
- Gamepad input events are observed while the app is active. The input tester reports Android-delivered controls and does not read the desktop HID/XInput device catalog.

Third-party Rust sources and license notices are kept in `rust/vendor/`.


## Robustness

Before any Bluetooth call Rust asks `MainActivity.blePreflight`, which checks the BLE feature, the runtime permissions for the running Android version (`BLUETOOTH_SCAN`/`BLUETOOTH_CONNECT` on 12+, location on 8–11), the radio state and, on 8–11 without a bonded controller, location services. Each failure becomes a translated message and opens the matching system prompt or settings page. USB access never throws into native code (`UsbHid.open`/`command` catch everything), pending JNI exceptions are cleared, and the release profile unwinds so a panic on the BLE worker thread becomes an error instead of closing the app.

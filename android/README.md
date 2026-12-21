# Android app

Native Android app built with Slint and Rust. The mobile UI follows Material 3 Expressive with the neutral palette shared with the desktop app: solid tonal surfaces, a docked navigation bar with three destinations (Controller, Tuning, Test), expressive shape morphing on buttons and selection, and calm standard layouts elsewhere. The app bar carries a connection pill and a settings button; settings (theme, language, activity log, about) open in a bottom sheet.

The interface is localized in English and Russian. The language follows the Android per-app or system locale and can be switched in settings. Slint views and Rust messages use the bundled catalogs in `rust/locales/`. The theme follows system night mode unless set to Light or Dark. On Android 12 and later the settings sheet can switch between the Stadia coral and the Material You system accent. Kotlin supplies the palette, system bar insets and haptic feedback through the native bridge.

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
├── app/src/main/kotlin/
│   ├── dev/stadia/hidconfig/  NativeActivity, Bluetooth, USB, input, appearance and preferences
│   ├── com/nonpolynomial/   Android GATT implementation for btleplug
│   └── io/github/gedgygedgy/  JNI futures, streams and callbacks
└── rust/
    ├── src/lib.rs       Rust BLE, protocol, and UI event handling
    ├── src/i18n.rs      Runtime translations for Rust-side messages
    ├── locales/         English and Russian gettext catalogs
    ├── ui/app.slint     Mobile application views
    ├── ui/theme.slint   Material 3 Expressive tokens
    └── ui/components/   Navigation bar, buttons, sliders, dialogs and controller artwork
```

`MainActivity` forwards lifecycle and input events. The Bluetooth preflight uses an MVI reducer to turn user intents and prompt results into immutable state and one system effect at a time. Rust owns connection and tuning state, protocol commands and the Slint views. The Kotlin JNI entry points and settings file retain the data and calling contracts expected by the native code, including the original `ui` preference keys and values.

## Requirements

- JDK 21 with `JAVA_HOME` set to the JDK. AGP 9.3.0 provides built-in Kotlin.
- Android SDK platform 36, Build Tools 36.0.0, and NDK `29.0.14206865`.
- Rust and `cargo-ndk`, with the Rust targets for the selected ABIs. ARMv7 builds Skia from source and needs Clang, libclang, Ninja and Python. On Windows, set `LIBCLANG_PATH` to the directory containing `libclang.dll`.
- Use the checked-in Gradle 9.9.4 wrapper; no system Gradle installation is needed.

Install the default ARM targets and cargo-ndk:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi
cargo install cargo-ndk --locked
```

Set `ANDROID_HOME` to the Android SDK directory. Gradle uses the configured NDK and builds the Rust library into `app/build/`, with Cargo intermediates under `app/build/rust-target`. It does not write native libraries into the source tree.

## Build and test

From this directory (on Windows use `gradlew.bat`):

```sh
./gradlew --no-daemon assembleDebug -PrustProfile=debug
./gradlew --no-daemon assembleRelease -PrustProfile=release
./gradlew --no-daemon testDebugUnitTest
./gradlew --no-daemon lintDebug
```

By default the build produces ARM64, ARMv7, and universal APKs. Release APKs use R8 and resource shrinking and are **unsigned** by default. For an installable local or CI-only release, explicitly pass `-PsignReleaseWithDebugKey=true`; this key is not suitable for production. Production signing must be configured separately. The default Rust profile is `release`; use `-PrustProfile=debug` to select debug.

For an x86-64 emulator, install `rustup target add x86_64-linux-android`, then build with `./gradlew assembleDebug -PrustProfile=debug -PandroidAbis=x86_64`. The `androidAbis` property accepts a comma-separated selection from `arm64-v8a`, `armeabi-v7a`, and `x86_64`; it controls both native compilation and APK splits. Use the defaults for ARM deliverables. Local JVM tests use `junit:junit:4.13.2` via `testImplementation`; they do not require an emulator.

The Rust release profile optimizes for size, strips symbols, and unwinds on panic. CI builds both Rust profiles and explicitly debug-signs its minified release artifact.

## Android behavior

- Selecting Bluetooth requests Nearby Devices access on Android 12 and later, or fine location on Android 8–11. The same connection attempt continues after permission is granted and Bluetooth is enabled. Legacy scanning also checks location services when there is no bonded controller.
- Selecting USB requests access to the attached controller when needed. The app continues the same connection attempt after Android grants access. A refusal or unplugged controller ends the attempt.
- A bonded controller address is tried before BLE scanning. If Android already owns the controller connection as a system HID gamepad, disconnect or forget that device in Bluetooth settings before retrying GATT configuration.
- Gamepad input events are observed while the app is active. The input tester reports Android-delivered controls and does not read the desktop HID/XInput device catalog.

The Kotlin Bluetooth backend follows the JNI API of btleplug 0.11.8 and jni-utils 0.1.1. The Rust backend remains in `rust/vendor/`. The APK includes their license notices under `assets/licenses`.

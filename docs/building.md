# Building from source

Everything is built in CI on every push — check the
[Actions tab](https://github.com/gdlbo/stadia-plus/actions) for ready
artifacts before building locally. The commands below match CI.

## Desktop app

Rust + Slint, Windows and Linux. Two binaries: the GUI
(`stadia-hid-config`, feature `gui`) and the CLI
(`stadia-hid-config-cli`, feature `cli`, the default).

Linux needs these system packages first:

```sh
sudo apt install pkg-config libudev-dev libdbus-1-dev libfontconfig1-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libgl1-mesa-dev
```

Then, from `desktop/`:

```sh
cargo build --locked --release --no-default-features --features gui --bin stadia-hid-config
cargo build --locked --release --no-default-features --features cli --bin stadia-hid-config-cli
cargo test  --locked --no-default-features --features gui
cargo test  --locked --no-default-features --features cli
```

On Linux, install the udev rules from `desktop/packaging/linux/` so the
app can open the controller without root. macOS is not built in CI and
is untested.

## Android app

Kotlin + Rust + Slint. You need JDK 21, Android SDK platform 36,
build-tools 36.0.0, NDK 29.0.14206865, `cargo-ndk`, and the Rust
targets `aarch64-linux-android` and `armv7-linux-androideabi`.

From `android/` (on Windows use `gradlew.bat`):

```sh
./gradlew --no-daemon assembleDebug   -PrustProfile=debug
./gradlew --no-daemon assembleRelease -PrustProfile=release
./gradlew --no-daemon testDebugUnitTest
./gradlew --no-daemon lintDebug
# x86_64 emulator:
./gradlew assembleDebug -PrustProfile=debug -PandroidAbis=x86_64
```

The release build is unsigned unless you provide your own signing.

## Firmware

C firmware for the NXP i.MX RT1061. You need the ARM GNU toolchain
(`arm-none-eabi-gcc`, CI uses 16.2.Rel1) and Python 3. The production
image is assembled by a PowerShell script; CI runs it on Windows.

```powershell
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1
```

Variants:

```powershell
# Diagnostic build with USB serial console
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1 -DiagnosticCdc
# Menu button reconnects Bluetooth when disconnected
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1 -StartReconnect
```

The image lands in `firmware/out/` with a build id of the form
`<version>+<commit>.<UTC time>`. Host-side unit tests live in
`firmware/source/` (`test_*.c`, `test_*.py`) and run on Linux in CI.

Install the result with the desktop app's Firmware tab — see
[Installing firmware](install-firmware.md). The scripts in
`firmware/tools/` are the reference and recovery path, not the normal
way to flash.

## Python tools

```sh
pip install hidapi
python python/stadia_gui.py
```

The vendored `stadiatool` has its own requirements:

```sh
pip install -r firmware/tools/stadiatool/requirements.txt
```

## Localization

Desktop and Android UI text lives in gettext catalogs, separate per app:
`desktop/locales/{en,ru}` and `android/rust/locales/{en,ru}`, each with
a `.pot` template. English is the source language; a missing translation
falls back to English. To add a language, copy the `en` catalog, translate
the `msgstr` entries, and register the locale in the app settings.

# Building from source

Everything is built in CI on every push — check the
[Actions tab](https://github.com/gdlbo/stadia-plus/actions) for ready
artifacts before building locally. The commands below match CI.

## Desktop app

Windows and Linux. Two binaries: the GUI (`stadia-hid-config`,
feature `gui`) and the CLI (`stadia-hid-config-cli`, feature `cli`,
the default).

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
app can open the controller without root. There is no build for other
desktop systems.

The GUI build embeds the `stadia-unlock` crate (`../stadia-unlock`) for
the FIELD_RETURN fuse burn.

## Unlock tool

`stadia-unlock` is both the library the desktop GUI embeds and a
standalone CLI. From `stadia-unlock/`:

```sh
cargo build --locked --release
cargo test  --locked
```

CI (`.github/workflows/unlock.yml`) uploads the standalone binaries as
`stadia-unlock-windows-x64` and `stadia-unlock-linux-x64` artifacts.

## Android app

You need JDK 21, Android SDK platform 36,
build-tools 36.0.0, NDK 29.0.14206865, `cargo-ndk`, and the Rust
targets `aarch64-linux-android` and `x86_64-linux-android`.

From `android/` (on Windows use `gradlew.bat`):

```sh
./gradlew --no-daemon assembleDebug   -PrustProfile=debug
./gradlew --no-daemon assembleRelease -PrustProfile=release
./gradlew --no-daemon testDebugUnitTest
./gradlew --no-daemon lintDebug
# Explicit x86_64-only build:
./gradlew assembleDebug -PrustProfile=debug -PandroidAbis=x86_64
```

The release build is unsigned unless you provide your own signing.

## Firmware

Firmware for the NXP i.MX RT1061. You need the ARM GNU toolchain
(`arm-none-eabi-gcc`, CI uses 16.2.Rel1) and Python 3. The production
image is assembled by a PowerShell script; CI runs it with `pwsh` on
Linux, and the same script works in Windows PowerShell.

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

The image lands in `firmware/out/`. Host-side unit tests live in
`firmware/source/` and run on Linux in CI.

Install the result from the desktop or web app's Firmware tab — see
[Installing firmware](install-firmware.md).

## Web version

Serve `web/` over HTTPS or localhost and open it in Chromium; tests
run with `node tests/run.mjs` from `web/`. Details: [web/README.md](../web/README.md).

## Python tools

```sh
pip install hidapi
python python/stadia_gui.py
```

The vendored `stadiatool` has its own requirements:

```sh
pip install -r firmware/tools/stadiatool/requirements.txt
```


# Building from source

Prebuilt downloads are generated on every push to `main` and tags in the [Actions tab](https://github.com/kr3st1k/stadia-plus/actions). The commands below match CI.

## Desktop app

Windows and Linux only. Builds two binaries: the GUI (`stadia-hid-config`, feature `gui`, embeds `../stadia-unlock`) and the CLI (`stadia-hid-config-cli`, feature `cli`, default).

On Linux, install the system packages first:

```sh
sudo apt install pkg-config libudev-dev libdbus-1-dev libfontconfig1-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libgl1-mesa-dev
```

From `desktop/`:

```sh
cargo build --locked --release --no-default-features --features gui,cli
cargo test  --locked --no-default-features --features gui,cli
```

On Linux, `desktop_ui` checks pixel-exact layout rendered with Windows fonts, so run the remaining tests and compile `desktop_ui` with `--no-run`:

```sh
cargo test --locked --no-default-features --features gui,cli --lib --bins --test desktop_notifications --test motion
cargo test --locked --no-default-features --features gui,cli --test desktop_ui --no-run
```

Install `desktop/packaging/linux/70-stadia-controller.rules` on Linux so the app can open the controller and update-mode devices without root.

## Unlock tool

`stadia-unlock` is both the library embedded by the desktop GUI and a standalone CLI (`stadia-unlock-windows-x64` and `stadia-unlock-linux-x64` in CI). On Linux, install `pkg-config` and `libudev-dev`.

From `stadia-unlock/`:

```sh
cargo build --locked --release
cargo test  --locked
```

## Android app

Requires JDK 25, Android SDK platform 36, build-tools `36.0.0`, NDK `30.0.16248370`, `cargo-ndk`, and the Rust targets `aarch64-linux-android` and `x86_64-linux-android` (add `armv7-linux-androideabi` only if building 32-bit ARM).

From `android/` (`gradlew.bat` on Windows):

```sh
./gradlew --no-daemon testDebugUnitTest lintDebug assembleDebug assembleRelease

# Single-variant / single-ABI examples:
./gradlew --no-daemon assembleDebug -PrustProfile=debug -PandroidAbis=arm64-v8a
./gradlew --no-daemon assembleRelease -PrustProfile=release -PandroidAbis=arm64-v8a
```

`armeabi-v7a` compiles Skia from C++ source (requires `clang`, `libclang-dev`, and `ninja-build` on Linux), so normal CI builds `arm64-v8a` only and builds both `arm64-v8a,armeabi-v7a` on tags and manual runs. Release APKs are unsigned unless you configure your own signing key (or pass `-PsignReleaseWithDebugKey=true`).

## Firmware

Targets the NXP i.MX RT1061. Requires `arm-none-eabi-gcc`, `arm-none-eabi-objcopy`, Python 3, and PowerShell (`powershell` on Windows or `pwsh` on Linux).

```powershell
# Production NOR image -> firmware/out/ (<name>.bin, .bin.sha256, .json)
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1

# Variants
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1 -DiagnosticCdc
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1 -StartReconnect
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1 -NoPackage
```

- `-DiagnosticCdc` keeps the USB serial console active
- `-StartReconnect` enables the Menu-to-reconnect wireless gesture (off in production because it can swallow Start during USB play)
- `-NoPackage` stops after the raw 1 MiB payload without assembling a bootable NOR image

Run the host-side C and Python tests with:

```sh
make -C firmware/source test
```

Flash the output image from the desktop or web app's Firmware tab — see [Installing firmware](install-firmware.md).

If running the vendored `stadiatool` scripts directly, install their dependencies with `pip install -r firmware/tools/stadiatool/requirements.txt`.

## Shared core

```sh
cargo test --locked --manifest-path shared/core/Cargo.toml
```

## Web version

Serve `web/` over `localhost` or HTTPS and open it in desktop Chromium. Run the tests from `web/`:

```sh
node tests/run.mjs
```

Details and limitations: [web/README.md](../web/README.md).

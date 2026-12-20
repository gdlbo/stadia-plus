# Stadia Controller — Android app (Slint)

Rust `cdylib` with a phone-adapted Slint UI (`rust/ui/app.slint`) and USB HID
and BLE transports (`btleplug`). The native Slint window provides controller
connection, profile selection, firmware diagnostics, stick calibration,
profile tuning, button remapping, maintenance actions, and an activity log.
The layout uses vertically stacked, scrollable sections and touch-sized
controls for phone screens.

## Layout

```
android/
  rust/            # Rust cdylib: slint + btleplug + android-activity
    src/lib.rs     # android_main, background BLE workers, protocol
    ui/app.slint   # shared UI
  app/             # Gradle app module (NativeActivity + Java helpers)
    src/main/java/
      dev/stadia/hidconfig/MainActivity.java   # lib load, initBle, permissions
      com/nonpolynomial/btleplug/android/impl/ # btleplug Android helpers
      io/github/gedgygedgy/rust/               # jni-utils Java helpers
```

## Prerequisites

* Android SDK with platform 34 and build-tools 34
* Android NDK r27c — `ANDROID_NDK_HOME` or `<sdk>/ndk/<version>`
* Rust (MSVC) + `cargo-ndk` and the `aarch64-linux-android` target:
  ```
  cargo install cargo-ndk
  rustup target add aarch64-linux-android
  ```

## Build

```
cd apps/hid-config/android-slint
gradlew assembleDebug        # or: gradle assembleDebug
```

`app/build.gradle.kts` runs before packaging:

```
cargo ndk -t arm64-v8a -o app/src/main/jniLibs build --release
```

The Gradle task passes `ANDROID_HOME`, `ANDROID_NDK_HOME` and `ANDROID_JAR` to
Slint's build script. The result is `app/build/outputs/apk/debug/app-debug.apk`.

## Android runtime notes

* `MainActivity` loads the cdylib explicitly and calls the native `initBle()`
  on the Java thread. That runs `jni_utils::init` + `btleplug::platform::init`,
  so `FindClass` resolves the btleplug Java helpers through the app classloader.
* All BLE operations run on worker threads and update the Slint UI through
  `slint::invoke_from_event_loop` — the Android ANR watchdog is never triggered.
* Skia's prebuilt libraries reference `std::__ndk1::__hash_memory`, which NDK
  r27's libc++ does not export. The cdylib provides a compatible symbol
  (`lib.rs`); no `libc++_shared.so` is packaged.
* The manifest uses `sensor` orientation and the Slint window is `full-screen`;
  the card width adapts (`root.width > 1000px ? 900px : root.width - 32px`), so
  the app fills both tablets and phones instead of letterboxing.
* Permissions: `BLUETOOTH_SCAN`/`BLUETOOTH_CONNECT` (requested at runtime on
  12+), plus legacy `BLUETOOTH`/`BLUETOOTH_ADMIN`/location for Android 8–11.

### Controller must be advertising

The app connects as a GATT client to the vendor service `0xFF10`. If the
controller is already connected to the phone as a **system BLE HID gamepad**
(Bluetooth settings), Android's own HID client owns the GATT link and service
discovery can fail with `no p_srcb`. The app first tries the **bonded address**
(`BluetoothAdapter.getBondedDevices()` → native `setBleAddress`) and only then
scans; all BLE work runs on a worker with a 30 s watchdog, so the UI never
hangs. If discovery still fails, disconnect/forget the controller in Bluetooth
settings and retry.

### Verified on hardware (Pixel 9 Pro XL, Android 13)

```
connected (BLE)
FW 2.0 · NVM ok · profile 3/5
current: Stadia BLE
```

The phone bond is LE Secure Connections, encrypted (`le_linkkey_known:T`,
`le_encrypted:T`). The controller must be in the **Stadia BLE** profile; the
vendor service does not require bonding.

### Bond persistence in firmware

The NVM record stores BLE bonds (`ble_store[2].bonds[4]`, LTK/peer/EDIV),
Classic link keys per profile (`g_profile_link_keys[profile][4]`) and the BT
base address (`bt_base`, appended after the CRC so old blobs remain valid).
`nvm_apply()` restores them at boot. Bond/key adds and removals set
`g_ble_bond_dirty` / `g_bt_link_dirty`; `hid_cfg_poll()` calls `nvm_save()`.

The repeated host pairing prompt is fixed by one shared identity: every mode
uses the same `bt_base` address (the per-profile address masks were removed),
and classic link keys (`g_profile_link_keys[0]`) and BLE bonds (`ble_store[0]`)
use shared stores. The base and keys are persisted, so a power cycle or a mode
switch no longer presents a new device or loses the bond. Production image:
`stadia_profiles_a20_hidcfg_ble_prod.bin`,
`sha256=be15211a…` (`bonds` CLI / HID 0x70 shows save/load rc and `bt_base`).



## BLE protocol

Same 64-byte frame as the USB HID channel, over a vendor GATT service:

| element | UUID |
|---|---|
| Service | `0000FF10-0000-1000-8000-00805F9B34FB` |
| Command (write) | `0000FF11-…` |
| Reply (notify) | `0000FF12-…` |

The app scans for a device named `Stadia*`/`Xbox*` (or advertising the service),
waits for a live advert, subscribes to the reply characteristic, writes one
64-byte frame and collects whole notification frames until the opcode matches.
Stale notifications from a previous command are drained before each write.
MTU must be >= 67; Android negotiates this automatically for requests this size
(request MTU 247 on connect if needed).

## Firmware

The controller must expose the BLE service (see
`stadia-dualmode/docs/hid-config-protocol.md`). USB HID and BLE share the same
`hid_cfg_poll` handler in the firmware.

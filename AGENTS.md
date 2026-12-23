# AGENTS.md

Stadia+: custom firmware for the Google Stadia Controller (NXP i.MX RT1061) plus desktop (Windows/Linux), Android, and web (Chromium/WebHID) companion apps. Five profiles: `Switch Pro`, `Xbox`, `Stadia Classic`, `Stadia BLE`, `DualSense`.

Start from the map below and the area READMEs instead of scanning the whole tree.

## Where things live

| Path | What | Start here |
|---|---|---|
| `firmware/source/` | C firmware, mostly headers included by `main.c`: profiles (`controller_profile.h`, `switch_pro.h`, `ds_feedback.h`), 50-key tuning/remap/SOCD (`a20_tuning.h`), macros (`macro.h`), host slots (`host_slots.h`), audio rumble (`audio_rumble.h`), Assistant gestures & LED (`assistant_ux.h`, `assistant_brightness.h`, `led_control.h`), USB (`usb_wired.h`, `usb_profile_desc.h`, `usb_cdc.h`), BLE/Classic HID (`ble_hogp.h`, `ble_sc.h`, `bt_hid.h`, `report_pacer.h`), config protocol (`hid_config.h`), XIP-safe FlexSPI NVM (`nvm_flash.h`), host log (`host_log.h`), audio (`audio_*.h`, `a2dp_*.h`) | `firmware/source/README.md` |
| `firmware/tools/` | `build.ps1` (production NOR image -> `firmware/out/`), flashing/recovery scripts, vendored `stadiatool/` (flashloader blobs; bundled into desktop, picked manually in web) | `firmware/README.md` |
| `firmware/base/` | Stock image template (`bruce_pvt_a_prod_signed.bin`); `firmware/out/` is generated | — |
| `desktop/` | Rust + Slint (`renderer-skia`), Windows/Linux. GUI `stadia-hid-config` (feature `gui`), CLI `stadia-hid-config-cli` (feature `cli`, default). Key files: `src/desktop.rs`, `gui.rs`, `gui_pad.rs`, `gui_storage.rs`, `device_tools/`, `main.rs`, `flasher.rs`, `tools_data.rs`, `hid.rs`, `ble.rs`, `ble_winrt.rs`, `gamepad.rs`; `ui/`, `locales/` (`en`/`ru`/`zh_CN`), `packaging/linux/` udev rules | `desktop/README.md` |
| `android/` | Kotlin shell (`app/src/main/kotlin/dev/stadia/hidconfig/`: `MainActivity`, `UsbHid`, `BluetoothController`, `GamepadInput`, `FuseChecks`, `WindowAppearance`, `NativeBridge`) + Rust/Slint core (`rust/src/`, `rust/ui/`, `rust/locales/` `en`/`ru`/`zh`; patched `btleplug` vendored under `rust/vendor/btleplug`) | `android/README.md` |
| `stadia-unlock/` | `#![forbid(unsafe_code)]` Rust crate + CLI (`GPL-3.0-only`), rewrite of tchebb's `nxp-sdp-overrun` for the `FIELD_RETURN` eFuse unlock; embedded by desktop GUI (`Request::FuseBurn` in `desktop/src/device_tools/`) | `stadia-unlock/README.md` |
| `shared/core/` | Dependency-free `stadia-core` crate (`protocol`, `shaping`, `flasher`, `fuse_checks`, `i18n`); used by desktop and Android, ported to JS in `web/protocol.js` | `shared/README.md` |
| `shared/ui/` | Shared Slint pieces: Stadia pad drawing/guide, motion helpers, Material Symbols icons | `shared/README.md` |
| `web/` | Static vanilla-JS Chromium/WebHID app (USB only, GitHub Pages): `index.html`, `app.js`, `i18n*.js` (`en`/`ru`/`zh`), `tuning_ui.js`, `test_ui.js`, `flash_ui.js`, `macros_ui.js`, `protocol.js` (port of `shared/core`), `flasher.js` (port of `desktop/src/flasher.rs`), `tests/run.mjs` | `web/README.md` |
| `docs/` | `features.md`, `install-firmware.md`, `hotkeys.md`, `building.md` (canonical build commands) | — |
| `.github/workflows/` | CI: `desktop.yml`, `unlock.yml`, `android.yml`, `firmware.yml`, `pages.yml` | — |

Protocol or tuning changes usually span `firmware/source/` + `shared/core/` + `web/protocol.js`; check all three together before calling a change done.

## Verify (matches CI & `docs/building.md`)

Desktop (from `desktop/`; Linux needs the apt packages in `docs/building.md`):

```sh
cargo build --locked --release --no-default-features --features gui,cli
cargo test  --locked --no-default-features --features gui,cli
# Note: Linux CI runs --lib --bins --test desktop_notifications --test motion
# and compiles desktop_ui with --no-run (it checks Windows font pixels).
```

Android (from `android/`; toolchain versions in `docs/building.md#android-app`):

```sh
./gradlew --no-daemon testDebugUnitTest lintDebug assembleDebug assembleRelease
# single variants: assembleDebug -PrustProfile=debug, assembleRelease -PrustProfile=release
# Note: armeabi-v7a compiles Skia from source, so normal CI builds arm64-v8a only.
```

Firmware (`arm-none-eabi-gcc` + Python 3):

```sh
make -C firmware/source test                                       # host-side C + Python tests
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1  # production NOR image -> firmware/out/
# variants: -DiagnosticCdc, -StartReconnect, -NoPackage
```

Shared core, unlock tool, web:

```sh
cargo test --locked --manifest-path shared/core/Cargo.toml
cargo test --locked --manifest-path stadia-unlock/Cargo.toml
node tests/run.mjs                                                 # from web/
```

Run checks for every area you touched, not just the first one you edited.

## External references & provenance

- **SDL** — host behavior the firmware must match: `SDL_hidapi_stadia`, `SDL_hidapi_switch`, `SDL_hidapi_ps5` (framing, GUIDs, rumble/LED packets). Check SDL before changing report formats, VID/PID, version fields, or LED/rumble handling
- **Slint** — UI for desktop and Android (`desktop/Cargo.toml`, `android/rust/Cargo.toml`); bundled `.po` translations drive `@tr`
- **StadiaToolBox** — source of known stock-image SHA-256 hashes in `desktop/src/tools_data.rs`; referenced by `firmware/tools/flash_win.py` (with Stadia-CFW-Studio)
- **GaryOderNichts/StadiaController** — vendored in `firmware/tools/stadiatool/`; flashloader binaries are bundled into desktop and selected manually in web
- **tchebb/nxp-sdp-overrun** (`https://codeberg.org/tchebb/nxp-sdp-overrun`) — upstream source for `stadia-unlock/` (`GPL-3.0-only`); third-party Windows fallbacks linked from `docs/install-firmware.md` are `stadia-fuse-tool` and `stadia-hab-unlock`
- **Smaller provenance** — dekuNukem's Switch SPI notes and ToadKing's Switch Pro descriptor (`switch_pro.h`), Linux `hid-playstation` (`ds_feedback.h`), lemmingDev Xbox descriptor, `tiny_aes` and `sbc_decoder` (`firmware/source/vendor/`), NXP audio notice (`firmware/source/AUDIO-NXP-NOTICE.txt`), Google Material Symbols (`shared/ui/assets/`), `btleplug` (crates.io on desktop, vendored under `android/rust/vendor/`)

Only credit in user-facing docs what the project actually uses.

## Project rules

- **Fuse / unlock**: lock-state checking works everywhere (desktop, Android, web; logic in `shared/core/src/fuse_checks.rs`). Burning the `FIELD_RETURN` eFuse is desktop-only (Windows/Linux), performed in-process by the desktop GUI via `stadia-unlock` (`Request::FuseBurn`), gated on the `Ready` preflight verdict and irreversibility acknowledgement. Never claim Android or web unlock, and never move the burn step there
- **Assistant button**: remap covers 16 buttons and Assistant is not one of them; do not add it back to remap or input tests. Its chords are controller gestures (profile selector tap-then-hold, LED brightness `Assistant + D-pad Up/Down`, multi-host slots `Assistant + D-pad Left/Right`). See `docs/hotkeys.md`
- **No gyro/IMU**: Stadia hardware has none. Do not add gyro, touchpad, or adaptive-trigger UI or claims (DualSense profile is basic only). Two ERM rumble motors (heavy left, light right) serve every profile; there are no separate trigger motors. The host chooses the player number / LED slot
- **Platforms, exactly**: Android, Windows, and Linux — never macOS. Web is Chromium on a computer, USB only. Switch Pro targets Nintendo Switch including OLED (tested on Switch OLED)
- **Locales `en`/`ru`/`zh` parity**: every new or changed string lands in all three in the same change — `desktop/locales/` (`en`/`ru`/`zh_CN` `.po`), `android/rust/locales/` (`en`/`ru`/`zh`), `shared/core` catalogs, and the string tables in `web/i18n_*.js`. No "Auto" language option: on first start the system language is saved as a normal choice
- **Web cache-bust**: any web UI/JS/CSS change bumps the shared `?v=` token in `web/index.html` (stylesheet, icons, `app.js`) and in the ES module imports in `web/*.js`, all to the same new value
- **Comments & PRs**: production "why" only, short. No restating the obvious and no AI-to-AI justification ("like X", "so it doesn't crash"). PR descriptions describe the final state, not an iteration diary
- **Muse GitHub connector limits**: binary files are rejected and `.github/workflows/*` writes fail with 403 (no `workflows` permission). Hand the exact file content/path to the user instead; never base64-encode a binary to sneak it in
- **Merged ≠ verified on hardware**: firmware and app changes that touch the controller are unverified until tested on a real pad. State that plainly in PRs, docs, and replies. Never upgrade "written to do X" into "does X"
- **User-facing docs**: plain language, no tech-stack filler, install-at-your-own-risk disclaimer stays, no trailing periods in list or table items. Polling is fixed (USB 1000 Hz, Switch 250 Hz) — there is no setting

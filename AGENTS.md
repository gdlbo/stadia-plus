# AGENTS.md

Stadia+: custom firmware for the Google Stadia Controller (NXP i.MX RT1061)
plus desktop, Android and web companion apps. Five profiles: Switch Pro,
Xbox, Stadia Classic, Stadia BLE, DualSense. Start from the map below
instead of scanning the whole tree; each area has its own README.

## Where things live

| Path | What | Start here |
|---|---|---|
| `firmware/source/` | Firmware, C, mostly header modules included by `main.c`: profiles (`controller_profile.h`), tuning/remap (`a20_tuning.h`), macros (`macro.h`), host slots (`host_slots.h`), Assistant gestures (`assistant_ux.h`), USB (`usb_wired.h`, `usb_profile_desc.h`), BLE/Classic HID (`ble_hogp.h`, `bt_hid.h`), config protocol (`hid_config.h`), NVM (`nvm_flash.h`), audio (`audio_*.h`, `a2dp_*.h`), DualSense feedback (`ds_feedback.h`) | `firmware/source/README.md` |
| `firmware/tools/` | `build.ps1` (production NOR image), flashing/recovery scripts, vendored `stadiatool/` (flashloader data, not bundled into web) | `firmware/README.md` |
| `firmware/base/` | Stock image used as build template; `firmware/out/` is generated | — |
| `desktop/` | Rust + Slint 1.8 app, Windows/Linux. GUI `stadia-hid-config` (feature `gui`), CLI `stadia-hid-config-cli` (feature `cli`, default). `src/gui.rs`/`desktop.rs` UI, `main.rs` CLI, `flasher.rs`+`tools_data.rs` installer, `hid.rs`/`ble.rs`/`ble_winrt.rs` transports, `gamepad.rs` tester input; `ui/` Slint views, `locales/` en/ru/zh_CN, `packaging/linux/` udev rules | `desktop/README.md` |
| `android/` | Kotlin shell (`app/src/main/kotlin/dev/stadia/hidconfig/`: activity, USB, Bluetooth, input, appearance) + Rust/Slint core (`rust/src/`, `rust/ui/`, `rust/locales/` en/ru/zh; `rust/vendor/btleplug` is vendored, patched in) | `android/README.md` |
| `stadia-unlock/` | Rust crate + CLI: the FIELD_RETURN eFuse unlock (HID exploit payload, transport, workflow), a rewrite of tchebb's `nxp-sdp-overrun`. The desktop GUI embeds it for the burn action (`Request::FuseBurn` in `desktop/src/device_tools.rs`) | `stadia-unlock/README.md` |
| `shared/core/` | `stadia-core` crate, no dependencies: protocol, tuning math, settings export/import, i18n, `fuse_checks` (unlock checks only). Used by desktop and Android; web `protocol.js` is a port of it | `shared/README.md` |
| `shared/ui/` | Shared Slint pieces: pad drawing/guide, motion, Material Symbols icons | `shared/README.md` |
| `web/` | Vanilla JS, Chromium/WebHID, USB only, GitHub Pages. `app.js` UI + en/ru/zh strings, `protocol.js` port of `shared/core`, `flasher.js` port of `desktop/src/flasher.rs` | `web/README.md` |
| `python/` | Small tools: `stadia_hid.py` library/CLI, `stadia_gui.py`, `test_protocol.py` | `python/README.md` |
| `docs/` | `install-firmware.md`, `hotkeys.md`, `building.md` (canonical build commands) | — |
| `.github/workflows/` | CI: `desktop.yml`, `unlock.yml`, `android.yml`, `firmware.yml`, `pages.yml` | — |

Protocol or tuning changes usually span firmware + `shared/core` + web
port; check all three before calling a change done.

## Verify (commands match CI / `docs/building.md`)

Desktop (from `desktop/`; Linux needs the apt packages in `docs/building.md`):

```sh
cargo build --locked --release --no-default-features --features gui,cli
cargo test  --locked --no-default-features --features gui,cli
```

Android (from `android/`; JDK 21, SDK 36, NDK 29.0.14206865, `cargo-ndk`):

```sh
./gradlew --no-daemon testDebugUnitTest lintDebug assembleDebug assembleRelease
# single variants: assembleDebug -PrustProfile=debug, assembleRelease -PrustProfile=release
```

Firmware (ARM GNU toolchain `arm-none-eabi-gcc` + Python 3):

```sh
make -C firmware/source test          # host-side C + Python tests
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1   # production image -> firmware/out/
# variants: -DiagnosticCdc, -StartReconnect
```

Shared core, unlock tool, web, python:

```sh
cargo test --locked --manifest-path shared/core/Cargo.toml
cargo test --locked --manifest-path stadia-unlock/Cargo.toml
node tests/run.mjs                    # from web/
python3 python/test_protocol.py
```

Run the checks for every area you touched, not just the one you edited.

## External references actually used in this repo

- **SDL** — host behaviour the firmware must match: `SDL_hidapi_stadia`,
  `SDL_hidapi_switch`, `SDL_hidapi_ps5` framing, GUIDs, rumble/LED packets.
  Cited in comments across `firmware/source/` (`stadia_hid_descriptor.h`,
  `ds_feedback.h`, `bt_hid.h`, `switch_pro.h`, `usb_cdc.h`, …). Check SDL
  before changing report formats, VID/PID, version fields or LED/rumble
  handling.
- **Slint 1.8** — UI for desktop and Android (`desktop/Cargo.toml`,
  `android/rust/Cargo.toml`); bundled `.po` translations drive `@tr`.
- **StadiaToolBox** — source of the known stock-image hashes in
  `desktop/src/tools_data.rs`; also referenced by `firmware/tools/flash_win.py`
  (with Stadia-CFW-Studio).
- **GaryOderNichts/StadiaController** — vendored as
  `firmware/tools/stadiatool/`; its flashloader data files are used by the
  desktop/web installers (user picks them in web; not bundled).
- **Unlock code** — `stadia-unlock/` is a Rust rewrite of tchebb's
  `nxp-sdp-overrun` (https://codeberg.org/tchebb/nxp-sdp-overrun); the
  desktop app embeds it for the fuse burn. Third-party fallbacks linked
  from `docs/install-firmware.md`: stadia-fuse-tool and stadia-hab-unlock
  (Windows), Stadia-Xbox-Firmware (Linux).
- Smaller provenance: dekuNukem's Switch SPI notes (`switch_pro.h`),
  Linux `hid-playstation` (`ds_feedback.h`), lemmingDev Xbox descriptor,
  tiny-AES-c and SBC decoder in `firmware/source/vendor/`, Google Material
  Symbols in `shared/ui/assets/`, btleplug (crates.io on desktop, vendored
  under `android/rust/vendor/`).

Credits in user-facing docs only for what is actually used.

## Project rules

- **Fuse/unlock:** lock-state checking works everywhere (desktop, Android,
  web; logic in `shared/core/src/fuse_checks.rs`). Burning the fuse is a
  desktop-only step (Windows/Linux) done in-process by the desktop GUI
  through the `stadia-unlock` crate (`Request::FuseBurn`), gated on the
  `Ready` preflight verdict and the irreversibility acknowledgement. Never
  claim Android or web unlock, and never move the burn step there.
- **Assistant button:** remap covers 16 buttons and Assistant is not one
  of them; do not add it back to remap or to input tests. Its chords are
  controller gestures: Assistant + D-pad Left/Right
  switches multi-host slots (1–4 per profile), Assistant + D-pad Up/Down is
  LED brightness, tap-then-hold selects the profile. See `docs/hotkeys.md`.
- **No gyro/IMU:** the Stadia hardware has none. Do not add gyro, touchpad
  or adaptive-trigger UI or claims (DualSense profile is basic only). Two
  rumble motors (heavy left, light right) serve every profile; there are no
  separate trigger motors. Player number/LED slot is chosen by the host.
- **Platforms, exactly:** apps are Android, Windows and Linux — never
  macOS. Web is Chromium on a computer, USB only. The Switch Pro profile
  targets Nintendo Switch including OLED (tested on Switch OLED).
- **Locales en/ru/zh, parity everywhere:** a new or changed string lands in
  all three in the same change — `desktop/locales/` (en/ru/zh_CN `.po`),
  `android/rust/locales/` (en/ru/zh), shared-core catalogs, and the string
  tables in `web/app.js`. No language "Auto" option: on first start the
  system language is saved as a normal choice.
- **Web cache-bust:** any web UI/JS/CSS change bumps the shared `?v=` token
  in `web/index.html` (stylesheet + `app.js`) and in the `protocol.js` /
  `flasher.js` imports in `web/app.js`, all to the same new value.
- **Comments:** production "why" only, short. No restating the obvious, no
  AI-to-AI justification ("like X", "so it doesn't crash"). PR descriptions
  describe the final state, not the iteration diary.
- **Pushing via the Muse GitHub connector:** binary files are rejected and
  `.github/workflows/*` writes fail with 403 (no `workflows` permission).
  Such files are applied manually by the user — hand over the exact file
  content/path instead. Never encode a binary as base64 text to sneak it in.
- **Merged ≠ verified on hardware.** Firmware and app changes that touch
  the controller are unverified until tested on a real pad; say so plainly
  in PRs, docs and replies (macros, host slots and audio vibration are
  currently in that state). Do not upgrade "written to do X" into "does X".
- **Docs for users:** plain language, no tech-stack filler, install-at-
  your-own-risk disclaimer stays, no trailing periods in list/table items.
  Polling is fixed (USB 1000 Hz, Switch 250 Hz) — there is no setting.
- **Web hardware check (not done yet):** INFO/profile read, tuning
  load/apply, macro save/playback, SDP entry, flashloader upload, full
  flash on an unlocked controller (Windows + Linux Chrome); watch
  feature-report reply shape, SDP output report sizes (17/1025 bytes),
  and whether Chrome exposes the SDP/flashloader collections.

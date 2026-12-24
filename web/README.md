# Stadia+ Web

Static vanilla-JS companion app using WebHID, hosted on GitHub Pages at `https://kr3st1k.github.io/stadia-plus/`. Nothing to install — open it in Chromium (Chrome or Edge) on Windows or Linux with the controller plugged in over USB. Supports English, Russian, and Simplified Chinese, with a light/dark theme toggle.

> **Use at your own risk.** Flashing firmware can brick your controller, and custom firmware requires a permanent one-time unlock done in the desktop app. Read [docs/install-firmware.md](../docs/install-firmware.md) before flashing.

## Views & capabilities

- **Overview**: USB connect/disconnect, firmware version/build/battery status, quick profile switching, and bootloader lock-state check
- **Tuning**: full per-profile tuning, 16-button remap (Assistant excluded), turbo, SOCD, calibration, runtime debug console flag, and 4-slot macro editor (full option list in [docs/features.md](../docs/features.md#customization-and-tuning))
- **Profiles**: export and import profile tuning records as shareable codes
- **Input test**: live buttons, sticks, and triggers (also accessible as a standalone input test on browsers without WebHID)
- **Firmware**: USB flashing via `flasher.js` (port of `desktop/src/flasher.rs`) with image validation, ≥ 10% battery gate when readable, and step-by-step progress
- **Log drawer**: live session activity log and controller host output-report log

## Requirements & limitations

- **Desktop Chromium over USB only**: no Bluetooth, Firefox, Safari, or mobile browsers (on a phone, use the [Android app](../android/README.md))
- **No in-browser unlock**: checks lock state only; burning the `FIELD_RETURN` eFuse is desktop-only (Windows or Linux) via the Stadia+ desktop app. A locked controller can still reinstall official Google stock firmware here
- **Manual flashloader & device selection**: the third-party flashloader/FCB binaries (`restricted_ivt_flashloader.bin`, `flashloader_fcb_get_vendor_id.bin`, `flashloader_fcb_w25q128jw.bin`) from `firmware/tools/stadiatool/data/` are not bundled with the static site — pick them when prompted, and re-select the WebHID device as it re-enumerates across SDP (`1fc9:0135`) and flashloader (`15a2:0073`)
- **Linux permissions**: install `desktop/packaging/linux/70-stadia-controller.rules` first so Chromium can open hidraw devices

## Structure, local dev & tests

| File | Role |
|---|---|
| `index.html` | Page shell, theme/lang bootstrap, and view markup |
| `app.js` | App shell, WebHID session handling, navigation, and unlock check |
| `i18n.js`, `i18n_en.js`, `i18n_ru.js`, `i18n_zh.js` | `en`/`ru`/`zh` string tables and locale formatting helpers |
| `tuning_ui.js`, `macros_ui.js`, `test_ui.js`, `flash_ui.js` | Tuning, macro editor, input tester/diagnostics, and flashing UI modules |
| `protocol.js` | JS port of `shared/core` (framing, opcodes, tuning v2, macros, export/import, image checks) |
| `flasher.js` | WebHID SDP/flashloader transport with declared output-report sizing and collection selection |
| `styles.css` | Styling and light/dark themes |
| `tests/run.mjs` | Node test suite mirroring the desktop protocol and flasher tests |

Serve `web/` over `localhost` or HTTPS to test WebHID locally, and run the unit tests from `web/`:

```sh
node tests/run.mjs
```

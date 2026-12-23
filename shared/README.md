# Shared code

Shared Rust crate and Slint UI components used by both `desktop/` and `android/rust/` so framing, shaping math, safety checks, translations, and pad visuals stay identical across platforms. The web app maintains a JS port of `core/` in `web/protocol.js`.

## `core/` (`stadia-core`, MIT)

Zero external dependencies. Contains five modules under `core/src/`:

| Module | Contents |
|---|---|
| `protocol/` | 64-byte vendor HID framing (`0x5A` magic, report ID `0x10`, transaction tag, XOR checksum), opcodes (`OP_INFO` through `OP_SET_MACRO`, `OP_NVM_DIAGNOSTICS`), capability flags (`CAP_TUNING` through `CAP_AUDIO_RUMBLE`), split into `mod.rs`, `tuning.rs` (50-key v2 record with 25/36-key legacy compatibility, export/import), `host_log.rs`, and `macros.rs` |
| `shaping.rs` | Stick and trigger shaping math (deadzones, radial/square shape, outer/anti-deadzone, preset curves and custom exponents, trigger windows, digital press thresholds) matching firmware `a20_tuning.h` so live previews match hardware output |
| `flasher.rs` | Shared NXP SDP (`1fc9:0135`) → flashloader (`15a2:0073`) → NOR write protocol, bundled flashloader/FCB blobs, pure-Rust SHA-256, and `.bin` image validator used by desktop and Android |
| `fuse_checks.rs` | Lock-state checks only — contains no exploit payload and never burns a fuse. USB ID constants (`SDP_ID`, `FLASHLOADER_ID`, `STOCK_ID`, `BOOTLOADER_ID`), `SP`/`SE`/`FR Blank` product-string parsing, `91`–`94` engineering-sample serial guard, battery gates (≥ 30% unlock, ≥ 10% flash), and preflight/post-check verdicts. Used across desktop, Android, and web; fuse burning is desktop-only via `stadia-unlock` |
| `i18n.rs` | Shared English, Russian, and Simplified Chinese string catalog |

Run tests from the repo root:

```sh
cargo test --locked --manifest-path shared/core/Cargo.toml
```

## `ui/` (Slint)

| Path | Role |
|---|---|
| `stadia_pad.slint`, `pad_glyph.slint`, `pad_guide.slint` | Vector Stadia controller drawing and button guide shared by desktop and Android input testers |
| `motion.slint` | Shared easing and animation durations for sticks, triggers, and axis bars |
| `m3_icon.slint`, `assets/material-symbols/`, `licenses/` | Material Symbols icon component, font assets, and bundled third-party license files |

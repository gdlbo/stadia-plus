# stadia-unlock

Rust library (`stadia_unlock`, `#![forbid(unsafe_code)]`) and standalone CLI rewrite of Thomas Hebb's [`nxp-sdp-overrun`](https://codeberg.org/tchebb/nxp-sdp-overrun). Exploits a 3-byte buffer overrun in the NXP i.MX RT1060 BootROM's USB Serial Download Protocol handler (HAB 4.3.7) to execute unsigned Thumb code before `OCOTP.SW_STICKY` locks down the `FIELD_RETURN` eFuse.

The Stadia+ desktop app embeds this crate directly for its in-app unlock action; this package also builds as a standalone Windows or Linux CLI.

Two modes are supported:

- **Default**: installs a temporary ROMC patch valid for the current boot only (so tools like NXP `sdphost` can execute unsigned code during that session)
- **Permanent (`--permanent`)**: blows the `FIELD_RETURN` eFuse so the device accepts unsigned firmware permanently

> **WARNING:** Permanent mode is irreversible and puts the device into field-return mode. Only run it on hardware you own.

## Build

Requires Rust and Cargo. On Linux, also install `build-essential`, `pkg-config`, and `libudev-dev`.

```sh
cargo build --locked --release
```

Output binary: `target/release/stadia-unlock`.

## Usage

Put the controller in SDP update mode (USB ID `1fc9:0135`), connect it directly over USB, and run (on Linux, use `sudo` or install `desktop/packaging/linux/70-stadia-controller.rules` first):

```sh
# Temporary ROMC patch (current boot only)
sudo ./target/release/stadia-unlock

# Permanent FIELD_RETURN unlock
sudo ./target/release/stadia-unlock --permanent
```

Permanent mode requires explicit confirmation:

```text
THIS ACTION IS IRREVERSIBLE. Type "REOPEN" (case-sensitive) to permanently
reopen HAB on your device, or anything else to cancel:
```

Expected output:

- Temporary mode: `Exploit succeeded! HAB is disabled for this boot`
- Permanent mode: `Exploit written. "FR Blank RT Family" USB product string means success.`

After permanent mode, confirm the device enumerates as `FR Blank RT Family` (check in a Stadia+ app's bootloader status rather than relying on cached OS names). Do not flash custom firmware if the lock state reports unknown.

To dump the raw exploit payload without opening a USB device (pass `-` for stdout):

```sh
./target/release/stadia-unlock -w payload.bin
./target/release/stadia-unlock --permanent -w payload.bin
```

## Crate layout & tests

| Module | Role |
|---|---|
| `addresses.rs` | `RT1060` BootROM and peripheral symbol addresses |
| `layouts.rs` | Forged `usb_device_struct_t`, EHCI state, register, and dTD layouts |
| `memory.rs` | Deterministic buffer/offset builder |
| `thumb.rs` | Minimal Thumb instruction encoder |
| `shellcode.rs` | ROMC patch and `FIELD_RETURN` eFuse blow shellcode |
| `payload.rs` | Top-level `build_payload()`, `Mode`, and `Payload` types |
| `transport.rs` | `hidapi` transport (`windows-native` / `linux-static-hidraw`) |
| `workflow.rs` | Confirmation prompt, device run flow, and file writer |
| `error.rs` | Typed error definitions (`thiserror`) |

```sh
cargo test --locked
```

Tests are deterministic, touch no USB hardware, and verify both generated payloads byte-for-byte against fixtures produced by the upstream Python `nxp-sdp-overrun`:

- `tests/fixtures/romc.bin` (`0adfce31e1bd93b6acc999bbfae4dc907da793d828328467f6330daad0d90751`)
- `tests/fixtures/field_return.bin` (`8b9e475ea73e49f7c1c587569f9cff2b859581c22de805b068f222032354a6ab`)

## How the vulnerability works

HAB-closed RT1060 devices still expose SDP over USB HID, restricting memory access and rejecting unsigned execution. Crucially, SDP executes before the BootROM latches `FIELD_RETURN` via `OCOTP.SW_STICKY`, so arbitrary code running inside SDP can reopen HAB.

In the BootROM's MCUXpresso-derived USB stack, `sdp_hid_callback()` validates `reportLength <= 2048` and then points `reportBuffer` at `sdp_hid_request + 3`. A single HID `Set_Report` therefore writes 3 bytes past the 2048-byte `sdp_hid_request` buffer, landing directly on the low 3 bytes of the adjacent `sdp_dev` pointer. That lets the payload redirect `sdp_dev` anywhere in `0x20xx_xxxx` (DTCM/OCRAM) — including back into the report buffer itself.

The report length is deliberately 2047 bytes because exactly 2048 bytes hits a BootROM bug that stalls waiting for a zero-length packet. Meanwhile, `enable_mpu()` configures MPU regions in HAB-closed mode without actually enabling the MPU, so RAM-resident shellcode executes directly.

### Exploit flow

One HID report packs:
- Invalid report ID `0xFF`
- Forged `usb_device_struct_t` with an EP0OUT callback pointing to shellcode
- Forged `usb_device_ehci_state_struct_t` referencing the forged device, EHCI registers, and dTDs
- Forged EHCI registers and a completed EP0OUT dTD
- Thumb shellcode

Once the current transfer finishes, the next iteration of `sdp_usb_pump()` passes the corrupted `sdp_dev` pointer to `USB_DeviceEhciIsrFunction()`, invoking the forged EP0OUT callback:

- **Default mode** (ROMC patch):
  1. Disable I-cache
  2. Restore the original `sdp_dev` pointer
  3. Write the patch word to the ROMC data patch register
  4. Write the `HAB_GET_CONFIG` target address
  5. Enable ROMC patch 0 in data patch mode
  6. Return `kStatus_USB_Success`
- **Permanent mode** (`FIELD_RETURN` blow):
  1. Wait until `OCOTP_CTRL.BUSY` clears
  2. Exit early if `FIELD_RETURN` is already blown
  3. Configure OCOTP timing registers
  4. Clear `WR_UNLOCK`, `ERROR`, and `ADDR`
  5. Set `ADDR` to eFuse 0 and set `WR_UNLOCK`
  6. Blow `FIELD_RETURN`
  7. Wait until `OCOTP_CTRL.BUSY` clears
  8. Call `runBootloader()` through the BootROM API to reset back into SDP

### Reference BootROM symbols

From `imxrt1060.bootrom.bin` (SHA-256 `a5d9af17f0e21866774df91c1e634e955e72b1442aedd84c8aac8eefc8e58f8e`; names reflect MCUXpresso SDK equivalents since official symbols are unpublished):

| Symbol | Address |
|---|---|
| `sdp_usb_run()` | `0x0020_ef7c` |
| `sdp_usb_pump()` | `0x0020_ed38` |
| `enable_mpu()` | `0x0020_cab8` |
| `sdp_hid_callback()` | `0x0020_ea7e` |
| `sdp_hid_request` (`uint8_t[2048]`) | `0x2020_723c` |
| `sdp_dev` | `0x2020_7a3c` |
| `sdp_dev_cfg` | `0x2020_3d08` |
| `USB_DeviceClassInit()` | `0x0020_d758` |
| `USB_DeviceEhciIsrFunction()` | `0x0020_e34c` |

## License, provenance & references

Ported from Thomas Hebb's [nxp-sdp-overrun](https://codeberg.org/tchebb/nxp-sdp-overrun). Original work Copyright (C) 2026 Thomas Hebb, licensed under `GPL-3.0-only` (see `LICENSE`).

- [ROMC patch technique (Oxide)](https://oxide.computer/blog/exploiting-undocumented-hardware-blocks-in-the-lpc55s69)
- [Reference BootROM](https://github.com/Zenofex/SoC-BootROMs/blob/main/nxp/imxrt1060.bootrom.bin)
- [MCUXpresso USB stack](https://github.com/nxp-mcuxpresso/mcuxsdk-middleware-usb/tree/MCUX_2.11.0)
- [NXP `sdphost`](https://spsdk.readthedocs.io/en/latest/apps/sdphost.html)

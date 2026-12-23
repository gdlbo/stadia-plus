# stadia-unlock

This tool bypasses High-Assurance Boot (HAB) on the NXP i.MX RT1060. It uses a
3-byte buffer overrun in the USB Serial Download Protocol (SDP). The overrun
runs unsigned code before the BootROM exits.

The tool targets the i.MX RT1060 BootROM with HAB 4.3.7. The vulnerability
probably exists on other i.MX RT devices. Other devices need different
addresses.

The tool has two modes:

- Default mode patches the BootROM with the ROMC peripheral. The patch is valid
  for the current boot only
- Permanent mode blows the `FIELD_RETURN` eFuse. This change is permanent and
  cannot be undone

> **WARNING:** Permanent mode is irreversible. It puts the device in field
> return mode. Do not use permanent mode on a device that you do not own.

## Requirements

You need:

- A Windows or Linux computer
- A USB connection to the device in SDP mode
- Rust and Cargo
- On Linux, `build-essential`, `pkg-config` and `libudev-dev`
- Permission to access the HID device. Use `sudo` or the udev rule from
  `desktop/packaging/linux/`

The Stadia+ desktop app embeds this crate as a library, so the app can do
the permanent unlock itself. The standalone binary below is the scripted
path. See [Installing firmware](../docs/install-firmware.md).

## Build

Run these commands in `stadia-unlock`:

```sh
cargo build --locked --release
```

The binary is `target/release/stadia-unlock`.

## Use

1. Put the device in SDP mode
2. Connect the device to the computer with a USB cable
3. Make sure that `lsusb` shows `1fc9:0135`
4. Run the tool

For a temporary unlock, run:

```sh
sudo ./target/release/stadia-unlock
```

For a permanent unlock, run:

```sh
sudo ./target/release/stadia-unlock --permanent
```

Permanent mode shows this prompt:

```text
THIS ACTION IS IRREVERSIBLE. Type "REOPEN" (case-sensitive) to permanently
reopen HAB on your device, or anything else to cancel:
```

Type `REOPEN` and press Enter to continue. Type anything else to cancel.

A successful temporary unlock shows:

```text
Exploit succeeded! HAB is disabled for this boot
```

You can then use standard SDP tools, such as NXP `sdphost`, to load and execute
an unsigned image during the same boot.

A successful permanent unlock shows:

```text
Exploit written. "FR Blank RT Family" USB product string means success.
```

After permanent mode, the USB product string must be `FR Blank RT Family`.
Check the lock state in a Stadia+ app. Do not continue if the state is unknown.

### Write the payload to a file

Use `-w` or `--write-to-file` to write the payload and skip the USB device:

```sh
./target/release/stadia-unlock -w payload.bin
./target/release/stadia-unlock --permanent -w payload.bin
```

Use `-` as the file name to write the payload to standard output.

## Test

Run all tests with Cargo:

```sh
cargo test --locked
```

The tests compare both payloads with reference files produced by the original
Python tool (upstream `nxp-sdp-overrun`, Thomas Hebb). To regenerate them,
build each payload with the Python tool's `Mode.ROM_PATCH` and
`Mode.FIELD_RETURN` and compare against:

- `tests/fixtures/romc.bin`
  (`0adfce31e1bd93b6acc999bbfae4dc907da793d828328467f6330daad0d90751`)
- `tests/fixtures/field_return.bin`
  (`8b9e475ea73e49f7c1c587569f9cff2b859581c22de805b068f222032354a6ab`)

The tests do not access a USB device.

## How the vulnerability works

NXP BootROM SDP accepts memory read, memory write and execute commands over
UART or USB HID. SDP is active on HAB-closed devices. HAB closed mode limits the
memory ranges for SDP and prevents execution of unsigned code.

SDP runs before the BootROM locks the `FIELD_RETURN` eFuse with the
`OCOTP.SW_STICKY` register. Code that runs in SDP can therefore reopen a closed
HAB.

The USB SDP code uses a USB stack that matches the MCUXpresso SDK USB stack.
`USB_DeviceClassInit()` initializes one HID class. The class callback is
`sdp_hid_callback()`.

A HID `Set_Report` request calls `sdp_hid_callback()` with a
`usb_device_hid_report_struct_t`. The structure contains `reportType`,
`reportId` and `reportLength`. The callback selects the receive buffer and can
change `reportLength` or reject the report.

The BootROM uses a 2048-byte global buffer, `sdp_hid_request`. The callback
checks that `reportLength` is not more than 2048 bytes. It then sets
`reportBuffer` to `sdp_hid_request + 3`. A HID report can thus write 3 bytes
past the end of `sdp_hid_request`.

The next global variable is `sdp_dev`. Its first field is a 32-bit
little-endian pointer to a `usb_device_struct_t`. The overrun controls the low 3
bytes of this pointer. The pointer can therefore address all memory in the
`0x20xx_xxxx` range, which includes DTCM and OCRAM.

`sdp_usb_pump()` reads `sdp_dev` in an infinite loop while SDP uses USB. It
passes the pointer by value to `USB_DeviceEhciIsrFunction()`. The current HID
request completes before the corrupted pointer takes effect.

The BootROM calls `enable_mpu()` when HAB is closed. The function configures the
MPU regions but does not enable the MPU. Code in RAM can therefore execute
without a separate MPU change.

### Exploitation

The tool sends one HID report. The report contains:

- The invalid report ID `0xff`
- A forged `usb_device_struct_t` with an EP0OUT callback to shellcode
- A forged `usb_device_ehci_state_struct_t` that points to the forged device,
  forged EHCI registers and forged dTDs
- Forged EHCI registers that show a completed EP0OUT transfer
- A completed dTD for EP0OUT
- Thumb shellcode

The shellcode address is in the same report. The report is stored in
`sdp_hid_request`. The forged device callback runs the shellcode from RAM.

Default mode shellcode does these steps:

1. Disable the I-cache
2. Restore the `sdp_dev` pointer
3. Write the patch to the ROMC data patch register
4. Write the patch address for `HAB_GET_CONFIG`
5. Enable ROMC patch 0 in data patch mode
6. Return `kStatus_USB_Success`

Permanent mode shellcode does these steps:

1. Wait until `OCOTP_CTRL.BUSY` is clear
2. Exit if `FIELD_RETURN` is already blown
3. Set the OCOTP timing registers
4. Clear `WR_UNLOCK`, `ERROR` and `ADDR`
5. Set `ADDR` to eFuse 0 and set `WR_UNLOCK`
6. Blow `FIELD_RETURN`
7. Wait until `OCOTP_CTRL.BUSY` is clear
8. Call `runBootloader()` through the BootROM API to reset into SDP

The payload length is 2047 bytes. A report length of exactly 2048 bytes
triggers a device bug. The device then waits for a zero-length packet that
never arrives.

### BootROM symbols

The symbol names come from the MCUXpresso SDK USB stack. The BootROM does not
publish source code. Some names are not official.

| Symbol | Address |
| --- | --- |
| `sdp_usb_run()` | `0x0020_ef7c` |
| `sdp_usb_pump()` | `0x0020_ed38` |
| `enable_mpu()` | `0x0020_cab8` |
| `sdp_hid_callback()` | `0x0020_ea7e` |
| `sdp_hid_request` (`uint8_t[2048]`) | `0x2020_723c` |
| `sdp_dev` | `0x2020_7a3c` |
| `sdp_dev_cfg` | `0x2020_3d08` |
| `USB_DeviceClassInit()` | `0x0020_d758` |
| `USB_DeviceEhciIsrFunction()` | `0x0020_e34c` |

The reference BootROM is `imxrt1060.bootrom.bin` with SHA-256
`a5d9af17f0e21866774df91c1e634e955e72b1442aedd84c8aac8eefc8e58f8e`.

## Verification status

The Rust tool produces the same payload bytes as the original Python tool. The
test suite checks this byte-for-byte. The Rust binary is not yet tested on a
physical controller.

## Disclosure

The original author did not report this bug privately to NXP. Secure boot can
protect a device without a lock, as on some unlockable phones. Many embedded
devices use secure boot to prevent software changes on devices that the owner
owns. A vulnerability that reopens this access can stay unreported and does
not make a device less secure.

## Provenance

The original tool and vulnerability research are by Thomas Hebb (tchebb):
https://codeberg.org/tchebb/nxp-sdp-overrun

This directory contains a Rust rewrite of that tool. Original work Copyright
(C) 2026 Thomas Hebb. Licensed under GPL-3.0-only. See `LICENSE` and
`NOTICE.md`.

References:

- [ROMC patch technique](https://oxide.computer/blog/exploiting-undocumented-hardware-blocks-in-the-lpc55s69)
- [Reference BootROM](https://github.com/Zenofex/SoC-BootROMs/blob/main/nxp/imxrt1060.bootrom.bin)
- [MCUXpresso USB stack](https://github.com/nxp-mcuxpresso/mcuxsdk-middleware-usb/tree/MCUX_2.11.0)
- [NXP `sdphost`](https://spsdk.readthedocs.io/en/latest/apps/sdphost.html)

#pragma once
#include <stdint.h>

/* Nintendo Switch Pro Controller protocol constants, kept pure for host
 * tests: the USB HID report descriptor and the emulated SPI flash image
 * answered to subcommand 0x10 reads (shared by the Bluetooth and wired
 * paths, which both funnel into hid_handle_output). */

/* Genuine Pro Controller USB report descriptor, 203 bytes verbatim
 * (ToadKing's descriptor dump of a retail pad; the same bytes the USB
 * emulation projects copy). Report sizes including the ID byte: input
 * 0x30/0x21/0x81 and output 0x01/0x10/0x80/0x82 are all 64 bytes. The
 * 0x30 report declares 14 buttons, four 16-bit axes and a hat, then 52
 * constant bytes; the rest are vendor-defined 63-byte payloads.
 *
 * This replaces a synthetic 55-byte vendor-only descriptor that declared
 * no buttons or axes and omitted output report 0x82 entirely. Hosts that
 * classify by VID/PID (SDL/Steam) never looked at it, but a host that
 * validates the collection against the reports it expects (Windows
 * hidusb, WebHID) saw a device that could not be a Pro Controller. */
static const uint8_t k_switch_pro_report_desc[203] __attribute__((unused)) = {
    0x05, 0x01,                   /* Usage Page (Generic Desktop) */
    0x15, 0x00,                   /* Logical Minimum (0) */
    0x09, 0x04,                   /* Usage (Joystick) */
    0xA1, 0x01,                   /* Collection (Application) */
    0x85, 0x30,                   /*   Report ID (0x30) */
    0x05, 0x01,                   /*   Usage Page (Generic Desktop) */
    0x05, 0x09,                   /*   Usage Page (Button) */
    0x19, 0x01,                   /*   Usage Minimum (1) */
    0x29, 0x0A,                   /*   Usage Maximum (10) */
    0x15, 0x00,                   /*   Logical Minimum (0) */
    0x25, 0x01,                   /*   Logical Maximum (1) */
    0x75, 0x01,                   /*   Report Size (1) */
    0x95, 0x0A,                   /*   Report Count (10) */
    0x55, 0x00,                   /*   Unit Exponent (0) */
    0x65, 0x00,                   /*   Unit (None) */
    0x81, 0x02,                   /*   Input (Data,Var,Abs) */
    0x05, 0x09,                   /*   Usage Page (Button) */
    0x19, 0x0B,                   /*   Usage Minimum (11) */
    0x29, 0x0E,                   /*   Usage Maximum (14) */
    0x15, 0x00,                   /*   Logical Minimum (0) */
    0x25, 0x01,                   /*   Logical Maximum (1) */
    0x75, 0x01,                   /*   Report Size (1) */
    0x95, 0x04,                   /*   Report Count (4) */
    0x81, 0x02,                   /*   Input (Data,Var,Abs) */
    0x75, 0x01,                   /*   Report Size (1) */
    0x95, 0x02,                   /*   Report Count (2) */
    0x81, 0x03,                   /*   Input (Const,Var,Abs) */
    0x0B, 0x01, 0x00, 0x01, 0x00, /*   Usage (0x010001) */
    0xA1, 0x00,                   /*   Collection (Physical) */
    0x0B, 0x30, 0x00, 0x01, 0x00, /*     Usage (X) */
    0x0B, 0x31, 0x00, 0x01, 0x00, /*     Usage (Y) */
    0x0B, 0x32, 0x00, 0x01, 0x00, /*     Usage (Z) */
    0x0B, 0x35, 0x00, 0x01, 0x00, /*     Usage (Rz) */
    0x15, 0x00,                   /*     Logical Minimum (0) */
    0x27, 0xFF, 0xFF, 0x00, 0x00, /*     Logical Maximum (65535) */
    0x75, 0x10,                   /*     Report Size (16) */
    0x95, 0x04,                   /*     Report Count (4) */
    0x81, 0x02,                   /*     Input (Data,Var,Abs) */
    0xC0,                         /*   End Collection */
    0x0B, 0x39, 0x00, 0x01, 0x00, /*   Usage (Hat Switch) */
    0x15, 0x00,                   /*   Logical Minimum (0) */
    0x25, 0x07,                   /*   Logical Maximum (7) */
    0x35, 0x00,                   /*   Physical Minimum (0) */
    0x46, 0x3B, 0x01,             /*   Physical Maximum (315) */
    0x65, 0x14,                   /*   Unit (English Rotation) */
    0x75, 0x04,                   /*   Report Size (4) */
    0x95, 0x01,                   /*   Report Count (1) */
    0x81, 0x02,                   /*   Input (Data,Var,Abs) */
    0x05, 0x09,                   /*   Usage Page (Button) */
    0x19, 0x0F,                   /*   Usage Minimum (15) */
    0x29, 0x12,                   /*   Usage Maximum (18) */
    0x15, 0x00,                   /*   Logical Minimum (0) */
    0x25, 0x01,                   /*   Logical Maximum (1) */
    0x75, 0x01,                   /*   Report Size (1) */
    0x95, 0x04,                   /*   Report Count (4) */
    0x81, 0x02,                   /*   Input (Data,Var,Abs) */
    0x75, 0x08,                   /*   Report Size (8) */
    0x95, 0x34,                   /*   Report Count (52) */
    0x81, 0x03,                   /*   Input (Const,Var,Abs) */
    0x06, 0x00, 0xFF,             /*   Usage Page (Vendor Defined 0xFF00) */
    0x85, 0x21,                   /*   Report ID (0x21) */
    0x09, 0x01,                   /*   Usage (1) */
    0x75, 0x08,                   /*   Report Size (8) */
    0x95, 0x3F,                   /*   Report Count (63) */
    0x81, 0x03,                   /*   Input (Const,Var,Abs) */
    0x85, 0x81,                   /*   Report ID (0x81) */
    0x09, 0x02,                   /*   Usage (2) */
    0x75, 0x08,                   /*   Report Size (8) */
    0x95, 0x3F,                   /*   Report Count (63) */
    0x81, 0x03,                   /*   Input (Const,Var,Abs) */
    0x85, 0x01,                   /*   Report ID (0x01) */
    0x09, 0x03,                   /*   Usage (3) */
    0x75, 0x08,                   /*   Report Size (8) */
    0x95, 0x3F,                   /*   Report Count (63) */
    0x91, 0x83,                   /*   Output (Const,Var,Abs,Volatile) */
    0x85, 0x10,                   /*   Report ID (0x10) */
    0x09, 0x04,                   /*   Usage (4) */
    0x75, 0x08,                   /*   Report Size (8) */
    0x95, 0x3F,                   /*   Report Count (63) */
    0x91, 0x83,                   /*   Output (Const,Var,Abs,Volatile) */
    0x85, 0x80,                   /*   Report ID (0x80) */
    0x09, 0x05,                   /*   Usage (5) */
    0x75, 0x08,                   /*   Report Size (8) */
    0x95, 0x3F,                   /*   Report Count (63) */
    0x91, 0x83,                   /*   Output (Const,Var,Abs,Volatile) */
    0x85, 0x82,                   /*   Report ID (0x82) */
    0x09, 0x06,                   /*   Usage (6) */
    0x75, 0x08,                   /*   Report Size (8) */
    0x95, 0x3F,                   /*   Report Count (63) */
    0x91, 0x83,                   /*   Output (Const,Var,Abs,Volatile) */
    0xC0                          /* End Collection */
};

/* The shared button byte of a Switch report has no Assistant bit: bit 6
 * is reserved (bit 7 is the charging grip). Our btn_shared carries the
 * Stadia Assistant button there, so mask it out of every Switch report
 * instead of leaking a phantom reserved bit to the host. */
static inline uint8_t switch_shared_byte(uint8_t btn_shared) {
    return (uint8_t)(btn_shared & ~0x40u);
}

/* Battery/connection byte for wired reports: the real battery level and
 * charging bit from battery_byte (upper nibble), connection info 0x1
 * (USB) in the low nibble. The Bluetooth byte keeps low nibble 0. */
static inline uint8_t switch_usb_battery_byte(uint8_t battery_byte) {
    return (uint8_t)((battery_byte & 0xF0u) | 0x01u);
}

/* Regulated-voltage reply value for subcommand 0x50, derived from the
 * battery level nibble so it stays inside the documented curve ranges
 * (0x0528 at empty .. 0x0690 at full; level 8 lands at 0x0668, level 0
 * at 0x0528). */
static inline uint16_t switch_regulated_voltage(uint8_t battery_byte) {
    return (uint16_t)(0x0528u + ((battery_byte >> 4) & 0xEu) * 0x28u);
}

/* One byte of the emulated SPI flash image. Unmapped addresses read as
 * erased flash (0xFF), which is also what the user-calibration banks
 * (0x8010+) must return so hosts fall back to the factory data below.
 * Layout follows dekuNukem's spi_flash_notes. */
static inline uint8_t switch_spi_byte(uint32_t addr, const uint8_t bd_addr[6]) {
    /* Factory serial number (0x6000..0x600F): "XAW1" plus ten hex
     * digits from the low five MAC bytes, so each pad reports its own
     * serial instead of every unit sharing one. */
    static const char k_hex[] = "0123456789ABCDEF";
    uint8_t k_serial[16] = {'X', 'A', 'W', '1', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x00u, 0x00u};
    for (unsigned i = 0; i < 5u; ++i) {
        uint8_t v = bd_addr[4u - i];
        k_serial[4u + 2u * i] = (uint8_t)k_hex[v >> 4];
        k_serial[5u + 2u * i] = (uint8_t)k_hex[v & 15u];
    }
    /* Factory 6-axis calibration (0x6020..0x6037): accelerometer and
     * gyroscope origins at zero, sensitivity coefficients at the
     * documented defaults (accel 16384 = 0x4000, gyro 13371 = 0x343B),
     * each axis an int16 LE. Reading 0xFF here gave hosts coefficients
     * of -1 to scale motion data by. */
    static const uint8_t k_imu_cal[24] = {
        0x00u, 0x00u, 0x00u, 0x00u, 0x00u, 0x00u, /* accel origin XYZ */
        0x00u, 0x40u, 0x00u, 0x40u, 0x00u, 0x40u, /* accel coeff 16384 */
        0x00u, 0x00u, 0x00u, 0x00u, 0x00u, 0x00u, /* gyro origin XYZ */
        0x3Bu, 0x34u, 0x3Bu, 0x34u, 0x3Bu, 0x34u  /* gyro coeff 13371 */
    };
    /* Factory stick calibration (0x603D..0x604E), three packed 12-bit
     * X/Y pairs per stick. The group order differs per side: left is
     * max-above-center / center / min-below-center, right is center /
     * min-below-center / max-above-center. Centers are 0x800 and both
     * ranges are 0x540 (1344), matching the stick values we report. */
    static const uint8_t k_stick_cal[18] = {
        0x40u, 0x05u, 0x54u, /* left max above center 0x540/0x540 */
        0x00u, 0x08u, 0x80u, /* left center 0x800/0x800 */
        0x40u, 0x05u, 0x54u, /* left min below center 0x540/0x540 */
        0x00u, 0x08u, 0x80u, /* right center 0x800/0x800 */
        0x40u, 0x05u, 0x54u, /* right min below center 0x540/0x540 */
        0x40u, 0x05u, 0x54u  /* right max above center 0x540/0x540 */
    };
    /* Body / button / grip colors (0x6050..0x605B): Pro Controller
     * dark gray body and grips, white buttons. */
    static const uint8_t k_colors[12] = {0x32u, 0x32u, 0x32u, 0xFFu, 0xFFu, 0xFFu,
                                         0x32u, 0x32u, 0x32u, 0x32u, 0x32u, 0x32u};
    /* 6-axis horizontal offset (0x6080..0x6085). */
    static const uint8_t k_imu_offset[6] = {0x50u, 0xFDu, 0x00u, 0x00u, 0xC6u, 0x0Fu};
    /* Factory stick parameters (0x6086 left, 0x6098 right). The
     * deadzone is the 12-bit field at bytes 3..4: 0x096 (150), the Pro
     * Controller value, not the Joy-Con 0x0AE. */
    static const uint8_t k_stick_params[18] = {0x0Fu, 0x30u, 0x61u, 0x96u, 0x90u, 0xD9u,
                                               0xD4u, 0x14u, 0x54u, 0x41u, 0x15u, 0x54u,
                                               0xC7u, 0x79u, 0x9Cu, 0x33u, 0x36u, 0x63u};
    if (addr >= 0x6000u && addr < 0x6010u)
        return k_serial[addr - 0x6000u];
    if (addr == 0x6012u)
        return 0x03u; /* device type: Pro Controller */
    if (addr == 0x601Bu)
        return 0x01u; /* color information present (see 0x6050) */
    if (addr >= 0x6020u && addr < 0x6038u)
        return k_imu_cal[addr - 0x6020u];
    if (addr >= 0x603Du && addr < 0x604Fu)
        return k_stick_cal[addr - 0x603Du];
    if (addr >= 0x6050u && addr < 0x605Cu)
        return k_colors[addr - 0x6050u];
    if (addr >= 0x6080u && addr < 0x6086u)
        return k_imu_offset[addr - 0x6080u];
    if (addr >= 0x6086u && addr < 0x6098u)
        return k_stick_params[addr - 0x6086u];
    if (addr >= 0x6098u && addr < 0x60AAu)
        return k_stick_params[addr - 0x6098u];
    return 0xFFu;
}

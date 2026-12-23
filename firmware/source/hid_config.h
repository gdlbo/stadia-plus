#pragma once
#include <stdint.h>

/* ------------------------------------------------------------------------
 * Vendor HID configuration channel.
 *
 * A separate HID interface exposes a 64-byte feature report (ID 0x10) used to
 * read and apply controller settings over EP0.  Feature reports need no
 * endpoint; a small interrupt IN endpoint (0x85) is kept for events so that
 * Windows' hidusb is happy.
 *
 * Frame (little-endian):
 *   [0] 0x5A magic
 *   [1] opcode
 *   [2] payload length (0..59)
 *   [3..] payload
 *   [62] optional transaction byte, echoed by A20 SAVE and opcodes 0x20..0x30
 *   [63] XOR of bytes 0..62
 * Replies use opcode|0x80; errors use 0xFF + [status, opcode].
 * ---------------------------------------------------------------------- */

#define HID_CFG_MAGIC 0x5Au
#define HID_CFG_REPORT 0x10u

/* usage page 0xFF00, usage 1; feature report 0x10 (64 B) + input 0x11 (8 B) */
static const uint8_t k_cfg_hid_report[] = {
    0x06, 0x00,           0xFF, /* Usage Page (Vendor Defined 0xFF00) */
    0x09, 0x01,                 /* Usage (0x01) */
    0xA1, 0x01,                 /* Collection (Application) */
    0x85, HID_CFG_REPORT,       /*   Report ID 0x10 */
    0x15, 0x00,                 /*   Logical Minimum (0) */
    0x26, 0xFF,           0x00, /*   Logical Maximum (255) */
    0x75, 0x08,                 /*   Report Size (8) */
    0x95, 0x40,                 /*   Report Count (64) */
    0x09, 0x02,                 /*   Usage (0x02) */
    0xB1, 0x02,                 /*   Feature (Data,Var,Abs) */
    0x85, 0x11,                 /*   Report ID 0x11 */
    0x95, 0x08,                 /*   Report Count (8) */
    0x09, 0x03,                 /*   Usage (0x03) */
    0x81, 0x02,                 /*   Input (Data,Var,Abs) */
    0xC0                        /* End Collection */
};

/* bcdHID 1.11, little-endian: 0x11, 0x01 (was 0x11, 0x02 = "2.11"). */
static const uint8_t k_cfg_hid_desc[9] = {9,
                                          0x21,
                                          0x11,
                                          0x01,
                                          0,
                                          1,
                                          0x22,
                                          (uint8_t)sizeof(k_cfg_hid_report),
                                          (uint8_t)(sizeof(k_cfg_hid_report) >> 8)};

/* EP0 <-> main loop mailboxes.  The EP0 handler only copies bytes; all
 * parsing/applying happens in the main loop context. */
static volatile uint8_t g_hid_cfg_state[64]; /* device -> host (GET_REPORT) */
static volatile uint8_t g_hid_cfg_cmd[64];   /* host -> device (SET_REPORT) */
static volatile uint8_t g_hid_cfg_cmd_pending;
static volatile uint8_t g_hid_cfg_set_len;

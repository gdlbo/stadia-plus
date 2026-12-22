#pragma once
#include <stdint.h>

/* The default USB identity is unchanged CDC. Xbox mode adds interface 2 with
 * XUSB endpoints 0x83/0x03 while keeping CDC interfaces 0/1 for diagnostics. */
static const uint8_t k_dev_desc[18] = {18,   1,    0, 2, 2, 0, 0, 64, 0xc9,
                                       0x1f, 0x94, 0, 0, 1, 1, 2, 3,  1};
static const uint8_t k_xbox_dev_desc[18] = {18, 1,    0, 2, 0xef, 2, 1, 64, 0x5e,
                                            4,  0x8e, 2, 0, 2,    1, 2, 3,  1};
static const uint8_t k_cfg_desc[67] = {
    9, 2, 67,   0, 2,    1,    0,  0x80, 50, 9,  4, 0,    0,    1,  2, 2,    1,
    0, 5, 0x24, 0, 0x10, 1,    5,  0x24, 1,  0,  1, 4,    0x24, 2,  2, 5,    0x24,
    6, 0, 1,    7, 5,    0x81, 3,  16,   0,  16, 9, 4,    1,    0,  2, 0x0a, 0,
    0, 0, 7,    5, 2,    2,    64, 0,    0,  7,  5, 0x82, 2,    64, 0, 0};
static const uint8_t k_xbox_cfg_desc[115] =
    {
        9, 2,    115,  0,    3,  1, 0,    0x80, 50,   8,    0x0b, 0,    2,    2,
        2, 1,    0, /* CDC IAD */
        9, 4,    0,    0,    1,  2, 2,    1,    0,    5,    0x24, 0,    0x10, 1,
        5, 0x24, 1,    0,    1,  4, 0x24, 2,    2,    5,    0x24, 6,    0,    1,
        7, 5,    0x81, 3,    16, 0, 16,   9,    4,    1,    0,    2,    0x0a, 0,
        0, 0,    7,    5,    2,  2, 64,   0,    0,    7,    5,    0x82, 2,    64,
        0, 0,    9,    4,    2,  0, 2,    0xff, 0x5d, 1,    0,    17,   0x21, 0,
        1, 1,    0x25, 0x83, 20, 0, 0,    0,    0,    0x13, 3,    8,    0,    0,
        7, 5,    0x83, 3,    32, 0, 6,    7,    5,    3,    3,    32,   0,    6};

/* Wired Xbox identity. The retail 045E:028E is matched by xusb22.inf as a
 * whole device, which hides every other interface (configuration HID, audio)
 * on Windows and leaves no way to change the mode from an app. Keeping the
 * Microsoft vendor ID (Linux xpad matches Xbox 360 interfaces by vendor) with
 * a product ID no inbox driver lists makes Windows load the composite driver;
 * the MS OS 1.0 Extended Compat ID "XUSB10" then binds xusb22 to the gamepad
 * interface alone (MS-XUSBI, "Microsoft OS Descriptor"). */
#ifndef STADIA_XUSB_PID
#define STADIA_XUSB_PID 0x5D10u
#endif
#define STADIA_MSOS_VENDOR_CODE 0x5Du

/* Gamepad interrupt cadence in USB (micro)frames. Polling at 1 ms gives the
 * host the newest sample instead of one up to 4 ms old; the Switch identity
 * keeps 4 ms, which is what consoles are known to accept. */
static int usb_in_slow(void) {
    return g_controller_profile == PROFILE_SWITCH;
}
static uint8_t usb_in_interval(int high_speed) {
    if (usb_in_slow())
        return high_speed ? 6u : 4u;
    return high_speed ? 4u : 1u;
}
/* FRINDEX ticks (125 us microframes) between two IN reports. */
static unsigned usb_in_period(void) {
    return usb_in_slow() ? 32u : 8u;
}

/* Extended Compat ID feature descriptor (wIndex 4) for one XUSB function. */
static unsigned usb_xusb_compat(uint8_t *out, unsigned interface_number) {
    static const uint8_t head[16] = {40, 0, 0, 0, 0, 1, 4, 0, 1, 0, 0, 0, 0, 0, 0, 0};
    static const uint8_t id[8] = {'X', 'U', 'S', 'B', '1', '0', 0, 0};
    unsigned p = 0u;
    for (unsigned i = 0u; i < 16u; ++i)
        out[p++] = head[i];
    out[p++] = (uint8_t)interface_number;
    out[p++] = 1u;
    for (unsigned i = 0u; i < 8u; ++i)
        out[p++] = id[i];
    for (unsigned i = 0u; i < 14u; ++i)
        out[p++] = 0u; /* subCompatibleID + reserved */
    return p;
}

static int usb_has_xusb(uint8_t profile) {
    return STADIA_DS_PC || profile == 1u;
}
static uint16_t usb_profile_config(uint8_t *out, uint16_t capacity, uint8_t profile, int high_speed,
                                   int other_speed) {
    const uint8_t *src = usb_has_xusb(profile) ? k_xbox_cfg_desc : k_cfg_desc;
    uint16_t len = usb_has_xusb(profile) ? sizeof(k_xbox_cfg_desc) : sizeof(k_cfg_desc);
    if (capacity < len)
        return 0u;
    for (uint16_t i = 0u; i < len; ++i)
        out[i] = src[i];
    out[1] = other_speed ? 7u : 2u;
    if (other_speed)
        high_speed = !high_speed;
    for (uint16_t p = 0u; p + 2u <= len && out[p] >= 2u; p += out[p]) {
        if (out[p + 1u] == 5u && out[p] == 7u) {
            uint8_t ep = out[p + 2u];
            if (ep == 2u || ep == 0x82u) {
                uint16_t mps = high_speed ? 512u : 64u;
                out[p + 4u] = (uint8_t)mps;
                out[p + 5u] = (uint8_t)(mps >> 8);
            } else if (ep == 3u || ep == 0x83u) {
                out[p + 6u] = usb_in_interval(high_speed);
            }
        }
    }
    return len;
}

_Static_assert(sizeof(k_xbox_cfg_desc) <= 128u, "configuration must fit EP0 workspace");

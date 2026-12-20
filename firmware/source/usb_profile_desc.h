#pragma once
#include <stdint.h>

/* The default USB identity is unchanged CDC. Xbox mode adds interface 2 with
 * XUSB endpoints 0x83/0x03 while keeping CDC interfaces 0/1 for diagnostics. */
static const uint8_t k_dev_desc[18] = {
    18,1,0,2, 2,0,0,64, 0xc9,0x1f,0x94,0, 0,1,1,2,3,1
};
static const uint8_t k_xbox_dev_desc[18] = {
    18,1,0,2, 0xef,2,1,64, 0x5e,4,0x8e,2, 0,2,1,2,3,1
};
static const uint8_t k_cfg_desc[67] = {
    9,2,67,0,2,1,0,0x80,50,
    9,4,0,0,1,2,2,1,0,
    5,0x24,0,0x10,1, 5,0x24,1,0,1, 4,0x24,2,2, 5,0x24,6,0,1,
    7,5,0x81,3,16,0,16,
    9,4,1,0,2,0x0a,0,0,0,
    7,5,2,2,64,0,0, 7,5,0x82,2,64,0,0
};
static const uint8_t k_xbox_cfg_desc[115] = {
    9,2,115,0,3,1,0,0x80,50,
    8,0x0b,0,2,2,2,1,0, /* CDC IAD */
    9,4,0,0,1,2,2,1,0,
    5,0x24,0,0x10,1, 5,0x24,1,0,1, 4,0x24,2,2, 5,0x24,6,0,1,
    7,5,0x81,3,16,0,16,
    9,4,1,0,2,0x0a,0,0,0,
    7,5,2,2,64,0,0, 7,5,0x82,2,64,0,0,
    9,4,2,0,2,0xff,0x5d,1,0,
    17,0x21,0,1,1,0x25,0x83,20,0,0,0,0,0x13,3,8,0,0,
    7,5,0x83,3,32,0,6, 7,5,3,3,32,0,6
};

static int usb_has_xusb(uint8_t profile){return STADIA_DS_PC || profile==1u;}
static uint16_t usb_profile_config(uint8_t *out, uint16_t capacity,
                                   uint8_t profile, int high_speed, int other_speed) {
    const uint8_t *src = usb_has_xusb(profile) ? k_xbox_cfg_desc : k_cfg_desc;
    uint16_t len = usb_has_xusb(profile) ? sizeof(k_xbox_cfg_desc) : sizeof(k_cfg_desc);
    if (capacity < len) return 0u;
    for (uint16_t i = 0u; i < len; ++i) out[i] = src[i];
    out[1] = other_speed ? 7u : 2u;
    if (other_speed) high_speed = !high_speed;
    for (uint16_t p = 0u; p + 2u <= len && out[p] >= 2u; p += out[p]) {
        if (out[p + 1u] == 5u && out[p] == 7u) {
            uint8_t ep = out[p + 2u];
            if (ep == 2u || ep == 0x82u) {
                uint16_t mps = high_speed ? 512u : 64u;
                out[p + 4u] = (uint8_t)mps;
                out[p + 5u] = (uint8_t)(mps >> 8);
            } else if (ep == 3u || ep == 0x83u) {
                out[p + 6u] = high_speed ? 6u : 4u; /* 4 ms */
            }
        }
    }
    return len;
}

_Static_assert(sizeof(k_xbox_cfg_desc) <= 128u, "configuration must fit EP0 workspace");

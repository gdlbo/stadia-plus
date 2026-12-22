#pragma once
#include <stdint.h>

/* Composite USB configuration descriptor without the CDC interfaces.
 *
 * Layout (interface numbers):
 *   xbox=1: 0 XUSB gamepad, [1/2 UAC1 AC/AS], 3 config HID
 *   xbox=0: 0 HID gamepad,  [1/2 UAC1 AC/AS], 3 config HID
 * Without audio the config HID interface is 1 and there are 2 interfaces.
 *
 * This is a pure builder (no firmware globals) so it can be unit-tested on a
 * host: parse the result with a USB descriptor walker. */
static unsigned usb_cdc_off_config(uint8_t *out, unsigned cap, int xbox, unsigned channels,
                                   const uint8_t *gamepad_hid, const uint8_t *cfg_hid, int hs,
                                   int other) {
    /* Gamepad endpoints are polled every 1 ms (high speed bInterval 4 = 8
     * microframes, full speed 1 frame); usb_in_interval() keeps the slower
     * cadence for the Switch identity, which real hosts expect. */
    uint8_t gp_interval = usb_in_interval(hs != other);
    unsigned total = 9u + (xbox ? 40u : 32u) + (channels ? 99u : 0u) + 25u;
    if (cap < total)
        return 0u;

    unsigned p = 9u;

    /* --- gamepad interface 0 --- */
    if (xbox) {
        static const uint8_t ifd[9] = {9, 4, 0, 0, 2, 0xff, 0x5d, 1, 0};
        static const uint8_t hid[17] = {17, 0x21, 0, 1,    1, 0x25, 0x83, 20, 0,
                                        0,  0,    0, 0x13, 3, 8,    0,    0};
        const uint8_t epi[7] = {7, 5, 0x83, 3, 32, 0, gp_interval};
        const uint8_t epo[7] = {7, 5, 0x03, 3, 32, 0, gp_interval};
        for (unsigned i = 0; i < 9; ++i)
            out[p++] = ifd[i];
        for (unsigned i = 0; i < 17; ++i)
            out[p++] = hid[i];
        for (unsigned i = 0; i < 7; ++i)
            out[p++] = epi[i];
        for (unsigned i = 0; i < 7; ++i)
            out[p++] = epo[i];
    } else {
        static const uint8_t ifd[9] = {9, 4, 0, 0, 2, 3, 0, 0, 0};
        uint8_t epi[7] = {7, 5, 0x83, 3, 64, 0, gp_interval};
        uint8_t epo[7] = {7, 5, 0x03, 3, 64, 0, gp_interval};
        for (unsigned i = 0; i < 9; ++i)
            out[p++] = ifd[i];
        for (unsigned i = 0; i < 9; ++i)
            out[p++] = gamepad_hid[i];
        for (unsigned i = 0; i < 7; ++i)
            out[p++] = epi[i];
        for (unsigned i = 0; i < 7; ++i)
            out[p++] = epo[i];
    }

    /* --- UAC1 AC/AS interfaces 1 and 2 --- */
    if (channels) {
        const unsigned iface = 1u;
        const uint8_t audio[] = {
            8,
            11,
            (uint8_t)iface,
            2,
            1,
            0,
            0,
            0, /* IAD */
            9,
            4,
            (uint8_t)iface,
            0,
            0,
            1,
            1,
            0,
            0, /* AC */
            9,
            0x24,
            1,
            0,
            1,
            30,
            0,
            1,
            (uint8_t)(iface + 1), /* header */
            12,
            0x24,
            2,
            1,
            1,
            1,
            0,
            (uint8_t)channels,
            (uint8_t)(channels == 4 ? 0x33 : 3),
            0,
            0,
            0, /* input term */
            9,
            0x24,
            3,
            2,
            2,
            3,
            0,
            1,
            0, /* output term */
            9,
            4,
            (uint8_t)(iface + 1),
            0,
            0,
            1,
            2,
            0,
            0, /* AS alt 0 */
            9,
            4,
            (uint8_t)(iface + 1),
            1,
            1,
            1,
            2,
            0,
            0, /* AS alt 1 */
            7,
            0x24,
            1,
            1,
            1,
            1,
            0, /* format I */
            11,
            0x24,
            2,
            1,
            (uint8_t)channels,
            2,
            16,
            1,
            0x80,
            0xbb,
            0, /* format II */
            9,
            5,
            0x84,
            9,
            (uint8_t)(96u * channels),
            (uint8_t)((96u * channels) >> 8),
            (uint8_t)(hs != other ? 4 : 1),
            0,
            0, /* audio EP */
            7,
            0x25,
            1,
            0,
            0,
            0,
            0 /* CS EP */
        };
        for (unsigned i = 0; i < sizeof(audio); ++i)
            out[p++] = audio[i];
    }

    /* --- vendor config HID interface --- */
    {
        unsigned cfgif = channels ? 3u : 1u;
        const uint8_t ifd[9] = {9, 4, (uint8_t)cfgif, 0, 1, 3, 0, 0, 0};
        /* MPS 9: input report 0x11 is 8 bytes plus its report ID. */
        const uint8_t ep[7] = {7, 5, 0x85, 3, 9, 0, 10};
        for (unsigned i = 0; i < 9; ++i)
            out[p++] = ifd[i];
        for (unsigned i = 0; i < 9; ++i)
            out[p++] = cfg_hid[i];
        for (unsigned i = 0; i < 7; ++i)
            out[p++] = ep[i];
    }

    out[0] = 9;
    /* Other-speed configuration descriptor type is 7, not 2: answering
     * a type-7 request with a type-2 descriptor is exactly the kind of
     * inconsistency a host may reject the whole configuration for. */
    out[1] = other ? 7u : 2u;
    out[2] = (uint8_t)p;
    out[3] = (uint8_t)(p >> 8);
    out[4] = (uint8_t)(channels ? 4u : 2u);
    out[5] = 1;
    out[6] = 0;
    out[7] = 0x80;
    out[8] = 50;
    return p;
}

#pragma once
#include <stdint.h>
#include "host_log.h"
/* BT 0x31, see Linux hid-playstation and SDL_hidapi_ps5. */
static struct {
    uint32_t ok, bad, motors, lights;
    uint8_t light, r, g, b, extended, seq;
} ds_fb;
static uint32_t ds_crc(uint8_t seed, const uint8_t *p, unsigned n) {
    uint32_t c = ~0u;
    for (unsigned i = 0; i <= n; i++) {
        c ^= i ? p[i - 1] : seed;
        for (unsigned k = 0; k < 8; k++)
            c = (c >> 1) ^ ((0u - (c & 1u)) & 0xedb88320u);
    }
    return ~c;
}
static void ds_sign(uint8_t seed, uint8_t *p, unsigned n) {
    uint32_t c = ds_crc(seed, p, n - 4);
    for (unsigned i = 0; i < 4; i++)
        p[n - 4 + i] = (uint8_t)(c >> (8 * i));
}
/* Returns a HOST_LOG_* result. */
static int ds_output(const uint8_t *r, unsigned n) {
    if (n != 78 || r[0] != 0x31 || r[2] != 0x10) {
        ds_fb.bad++;
        return HOST_LOG_REJECTED;
    }
    uint32_t crc = ds_crc(0xa2, r, 74);
    for (unsigned i = 0; i < 4; i++)
        if (r[74 + i] != (uint8_t)(crc >> (8 * i))) {
            ds_fb.bad++;
            return HOST_LOG_REJECTED;
        }
    const uint8_t *c = r + 3;
    ds_fb.ok++;
    ds_fb.extended = 1;
    int motor_applied = 0;
    if ((c[0] & 1) || (c[38] & 4)) {
        bt_set_rumble((c[3] * 100u + 127) / 255, (c[2] * 100u + 127) / 255);
        ds_fb.motors++;
        motor_applied = 1;
    } else if (!c[0] && !c[1] && !c[38]) {
        bt_set_rumble(0, 0);
        ds_fb.motors++;
        motor_applied = 1;
    }
    if (c[1] & 8)
        ds_fb.light = 0;
    if (c[1] & 4) {
        ds_fb.light = 1;
        ds_fb.r = c[44];
        ds_fb.g = c[45];
        ds_fb.b = c[46];
        ds_fb.lights++;
    }
    return motor_applied ? host_log_result_motor() : HOST_LOG_ACCEPTED;
}
static void ds_input_full(const pro_input_t *in, uint8_t r[78], uint8_t battery, uint32_t time_us) {
    uint8_t s[18];
    profile_bt_input_frame(in, s);
    for (unsigned i = 0; i < 78; i++)
        r[i] = 0;
    r[0] = 0x31;
    r[1] = (uint8_t)((ds_fb.seq << 4) | 1);
    uint8_t *c = r + 2;
    for (unsigned i = 0; i < 4; i++)
        c[i] = s[2 + i];
    c[4] = s[9];
    c[5] = s[10];
    c[6] = ds_fb.seq++;
    c[7] = s[6];
    c[8] = s[7];
    c[9] = s[8];
    c[32] = c[36] = 0x80;
    c[52] = battery;
    uint32_t t = time_us * 3u;
    for (unsigned i = 0; i < 4; i++)
        c[27 + i] = (uint8_t)(t >> (8 * i));
    ds_sign(0xa1, r, 78);
}
/* Synthetic identity and nominal calibration values. */
static unsigned ds_feature(uint8_t id, const uint8_t addr[6], uint8_t r[64]) {
    unsigned n = id == 5 ? 41 : id == 9 ? 20 : id == 0x20 ? 64 : 0;
    if (!n)
        return 0;
    for (unsigned i = 0; i < n; i++)
        r[i] = 0;
    r[0] = id;
    if (id == 9) {
        for (unsigned i = 0; i < 6; i++)
            r[i + 1] = addr[i];
    }
    if (id == 5) {
        for (unsigned i = 7; i < 19; i += 4) {
            profile_put16(r + i, 8192);
            profile_put16(r + i + 2, (uint16_t)-8192);
        }
        profile_put16(r + 19, 512);
        profile_put16(r + 21, 512);
        for (unsigned i = 23; i < 35; i += 4) {
            profile_put16(r + i, 8192);
            profile_put16(r + i + 2, (uint16_t)-8192);
        }
        ds_fb.extended = 1;
    }
    ds_sign(0xa3, r, n);
    return n;
}

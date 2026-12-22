#pragma once
#include <stdint.h>
#include "host_log.h"
/* BT 0x31, see Linux hid-playstation and SDL_hidapi_ps5. */
static struct {
    uint32_t ok, bad, motors, lights;
    uint8_t light, r, g, b, extended, seq, player;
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
/* Battery status byte (common report offset 52): low nibble level 0..10,
 * high nibble power state (0 discharging, 1 charging, 2 complete). */
static uint8_t ds_battery_status(uint8_t percent, int charging) {
    unsigned level = ((unsigned)percent + 5u) / 10u;
    if (level > 10u)
        level = 10u;
    unsigned state = !charging ? 0u : percent >= 100u ? 2u : 1u;
    return (uint8_t)((state << 4) | level);
}
/* Lightbar + player-indicator half of a DualSense output common block,
 * shared by the Bluetooth (0x31) and USB (0x02) paths. valid_flag1
 * (c[1]): bit2 lightbar RGB at c[44..46], bit3 release LEDs, bit4
 * player indicator at c[43]. The player byte was previously ignored
 * entirely, so a host-assigned slot (SDL/Steam set it on open) never
 * showed anywhere and the pad looked like whatever slot the host's
 * enumeration order happened to give it. */
static void ds_apply_lights(const uint8_t *c) {
    if (c[1] & 8) {
        ds_fb.light = 0;
        ds_fb.player = 0;
        profile_player_set(0);
    }
    if (c[1] & 4) {
        ds_fb.light = 1;
        ds_fb.r = c[44];
        ds_fb.g = c[45];
        ds_fb.b = c[46];
        ds_fb.lights++;
    }
    if (c[1] & 16) {
        uint8_t player = profile_player_from_ds_pad_lights(c[43]);
        if (player != 0xFFu)
            ds_fb.player = player;
        profile_player_set(player);
    }
}
/* Returns a HOST_LOG_* result. */
static int ds_output(const uint8_t *r, unsigned n) {
    /* Two BT framings carry the same 47-byte common block: SDL sends
     * [0x31][seq<<4|0x02][common], Linux hid-playstation sends
     * [0x31][seq<<4][0x10][common]. The low nibble of byte 1 tells them
     * apart (2 vs 0); accepting only the Linux form silently dropped
     * every SDL rumble/LED packet over Bluetooth. */
    if (n != 78 || r[0] != 0x31 || ((r[1] & 0x0f) != 2 && ((r[1] & 0x0f) != 0 || r[2] != 0x10))) {
        ds_fb.bad++;
        return HOST_LOG_REJECTED;
    }
    uint32_t crc = ds_crc(0xa2, r, 74);
    for (unsigned i = 0; i < 4; i++)
        if (r[74 + i] != (uint8_t)(crc >> (8 * i))) {
            ds_fb.bad++;
            return HOST_LOG_REJECTED;
        }
    const uint8_t *c = r + ((r[1] & 0x0f) == 2 ? 2 : 3);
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
    ds_apply_lights(c);
    return motor_applied ? host_log_result_motor() : HOST_LOG_ACCEPTED;
}
/* battery is a ds_battery_status() byte; connect is the connect-state byte
 * (0x08 = USB attached, 0x01 = headphone) SDL reads at common offset 53. */
static void ds_input_full(const pro_input_t *in, uint8_t r[78], uint8_t battery, uint8_t connect,
                          uint32_t time_us) {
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
    /* Accel Z at 1g (8192 = the calibration feature's accel unit):
     * all-zero accel reads as free fall to hosts. */
    c[26] = 0x20;
    c[32] = c[36] = 0x80;
    c[52] = battery;
    c[53] = connect;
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
    /* Reading any of these over Bluetooth switches a real DualSense to
     * enhanced (0x31) reports; SDL reads 0x09 (serial) and 0x20 (firmware)
     * during init and may never read 0x05, so all three must enable it.
     * The USB feature path saves/restores ds_fb.extended around this call,
     * so a wired read does not flip the Bluetooth mode. */
    ds_fb.extended = 1;
    if (id == 9) {
        for (unsigned i = 0; i < 6; i++)
            r[i + 1] = addr[i];
    }
    if (id == 0x20) {
        /* Firmware version, LE at offset 44. SDL enables enhanced rumble
         * (valid_flag2 bit2) only for >= 0x0224, and Steam offers a Sony
         * firmware update below its known latest (0x0641 in 2026), which
         * the old 0x0224 floor triggered. Report BCD 99.99 instead: above
         * every real release, so neither gate ever fires. */
        profile_put16(r + 44, PROFILE_REPORTED_FW_BCD);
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
    }
    ds_sign(0xa3, r, n);
    return n;
}

#pragma once
#include <stdint.h>

/* Nintendo Switch HD-rumble helpers, kept pure for host tests.
 *
 * Each side is a 4-byte block. Neutral is 00 01 40 40 (some hosts send
 * 00 00 00 00). The high-frequency amplitude code lives in (r[1] & 0xFE);
 * the low-frequency amplitude code is
 * ((r[3] & 0x7F) << 1) | ((r[2] >> 7) & 1), with 0x80 as neutral.
 * Amplitude codes are logarithmic; treating the code as a percentage
 * overestimates quiet effects, which is preferable to losing them in the
 * ERM motors' dead zone, and strong effects still saturate at 100. */
static uint8_t switch_rumble_decode_side(const uint8_t r[4]) {
    uint32_t hf_raw = (uint32_t)(r[1] & 0xFEu);
    uint32_t lf_code = (((uint32_t)(r[3] & 0x7Fu)) << 1) | (((uint32_t)r[2] >> 7) & 1u);
    uint32_t lf_raw = (lf_code > 0x80u) ? (lf_code - 0x80u) : 0u;
    uint32_t hf_pct = (hf_raw * 100u) / 200u;
    uint32_t pct = (hf_pct > lf_raw) ? hf_pct : lf_raw;
    return (uint8_t)(pct > 100u ? 100u : pct);
}

/* Decode both sides of an output report's 8 rumble bytes. Returns nonzero
 * when either side requests vibration. A neutral block in a 0x01
 * subcommand packet means "no rumble update" (hosts such as SDL and
 * Chromium fill it with neutral/current data), so callers must not use it
 * to stop an active effect; report 0x10 with neutral data is the stop. */
static int switch_rumble_decode(const uint8_t rumble[8], uint8_t *left, uint8_t *right) {
    *left = switch_rumble_decode_side(rumble);
    *right = switch_rumble_decode_side(rumble + 4);
    return (*left != 0u) || (*right != 0u);
}

/* Host spelling variants seen around Steam/SDL: some stacks prepend a
 * zero report-ID placeholder byte, and the MCU data report 0x11 carries
 * the same rumble bytes as the rumble-only report 0x10. Accept both so
 * the effect is not silently dropped before decoding. */
static unsigned switch_output_skip(const uint8_t *p, unsigned n) {
    return (n >= 2u && p[0] == 0u &&
            (p[1] == 0x01u || p[1] == 0x10u || p[1] == 0x11u || p[1] == 0x80u))
               ? 1u
               : 0u;
}
static int switch_output_is_rumble_only(uint8_t id) {
    return id == 0x10u || id == 0x11u;
}

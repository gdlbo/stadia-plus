#pragma once
#include <stdint.h>
#include "rumble_adapt.h"

/* Nintendo Switch HD-rumble helpers, kept pure for host tests.
 *
 * Each side is a 4-byte block. Neutral is 00 01 40 40 (some hosts send
 * 00 00 00 00). The high-frequency amplitude code lives in (r[1] & 0xFE);
 * the low-frequency amplitude code is
 * ((r[3] & 0x7F) << 1) | ((r[2] >> 7) & 1), with 0x80 as neutral.
 * Amplitude codes are logarithmic; treating the code as a percentage
 * overestimates quiet effects, which is preferable to losing them in the
 * ERM motors' dead zone, and strong effects still saturate at 100. */
/* Band amplitudes of one side, each 0..100. The codes are logarithmic,
 * so these percentages are already perceptual: no extra curve on top. */
static void switch_rumble_bands(const uint8_t r[4], uint8_t *lf, uint8_t *hf) {
    uint32_t hf_raw = (uint32_t)(r[1] & 0xFEu);
    uint32_t lf_code = (((uint32_t)(r[3] & 0x7Fu)) << 1) | (((uint32_t)r[2] >> 7) & 1u);
    uint32_t lf_raw = (lf_code > 0x80u) ? (lf_code - 0x80u) : 0u;
    uint32_t hf_pct = (hf_raw * 100u) / 200u;
    *lf = (uint8_t)(lf_raw > 100u ? 100u : lf_raw);
    *hf = (uint8_t)(hf_pct > 100u ? 100u : hf_pct);
}

/* Decode both sides of an output report's 8 rumble bytes. Returns nonzero
 * when either side requests vibration. A neutral block in a 0x01
 * subcommand packet means "no rumble update" (hosts such as SDL and
 * Chromium fill it with neutral/current data), so callers must not use it
 * to stop an active effect; report 0x10 with neutral data is the stop. */
static int switch_rumble_decode(const uint8_t rumble[8], uint8_t *left, uint8_t *right) {
    uint8_t lf_l, hf_l, lf_r, hf_r;
    switch_rumble_bands(rumble, &lf_l, &hf_l);
    switch_rumble_bands(rumble + 4, &lf_r, &hf_r);
    int identical = 1;
    for (unsigned i = 0; i < 4; i++)
        if (rumble[i] != rumble[4 + i])
            identical = 0;
    if (identical) {
        /* SDL/Steam classic rumble on a Switch profile is not stereo HD:
         * the driver duplicates one block to both sides, encoding the
         * low-frequency (heavy) motor in the low band and the
         * high-frequency (light) motor in the high band at a fixed
         * ~150 Hz. Demixing the bands back onto Stadia's heavy-left /
         * light-right ERMs reconstructs the authored classic pair;
         * taking max(band) per side, as before, drove both motors at
         * max(low, high) and erased the distinction entirely. A native
         * effect that genuinely authors identical sides lands the same
         * way, which still reads as a centered effect with the low
         * timbre on the heavy motor and the high timbre on the light. */
        *left = lf_l;
        *right = hf_l;
    } else {
        /* Native stereo HD: keep the authored pan, combine each side's
         * bands energetically (the high band discounted: on an ERM the
         * speed needed for that band already produces force). */
        *left = rumble_mix_energy(lf_l, hf_l, 80u);
        *right = rumble_mix_energy(lf_r, hf_r, 80u);
    }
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

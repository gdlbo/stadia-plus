#pragma once
#include <stdint.h>
#include <string.h>

/* Button macros: 4 slots of up to 32 steps. A step holds a canonical
 * button mask (the a20_remap order, 17 buttons), both sticks and both
 * triggers as percentages, and a duration in 10 ms units. Slots are
 * stored in their own versioned NVM tail record, one CRC per slot, so a
 * damaged slot never invalidates the rest of the configuration. The
 * trigger is a chord of physical buttons; any other physical input
 * cancels playback. Stadia and Assistant cannot be part of a trigger or
 * a step: their chords belong to the controller gestures. */

enum {
    MACRO_SLOTS = 4,
    MACRO_MAX_STEPS = 32,
    MACRO_STEP_BYTES = 10,
    MACRO_HEADER_BYTES = 8,
    MACRO_SLOT_BYTES = MACRO_HEADER_BYTES + MACRO_MAX_STEPS * MACRO_STEP_BYTES + 4,
    MACRO_VERSION = 1,
    MACRO_BUTTONS = 17,
    MACRO_MAX_TOTAL_MS = 30000
};
#define MACRO_BUTTON_MASK ((1u << MACRO_BUTTONS) - 1u)
#define MACRO_FORBIDDEN_BITS ((1u << 10) | (1u << 16)) /* Stadia, Assistant */
#define MACRO_FLAG_ENABLED 1u

typedef struct {
    uint8_t version;
    uint8_t step_count;
    uint8_t trigger[3]; /* canonical button mask, little-endian */
    uint8_t flags;
    uint8_t reserved[2];
    uint8_t steps[MACRO_MAX_STEPS][MACRO_STEP_BYTES];
    uint8_t crc[4]; /* CRC32 of every byte before this field */
} macro_slot_t;
_Static_assert(sizeof(macro_slot_t) == MACRO_SLOT_BYTES, "macro slot layout");

static uint32_t macro_crc32(const uint8_t *p, uint32_t len) {
    uint32_t crc = 0xFFFFFFFFu;
    for (uint32_t i = 0u; i < len; ++i) {
        crc ^= p[i];
        for (uint32_t bit = 0u; bit < 8u; ++bit)
            crc = (crc >> 1) ^ (0xEDB88320u & (0u - (crc & 1u)));
    }
    return ~crc;
}

static uint32_t macro_mask24(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16);
}

static void macro_store_mask24(uint8_t *p, uint32_t mask) {
    p[0] = (uint8_t)mask;
    p[1] = (uint8_t)(mask >> 8);
    p[2] = (uint8_t)(mask >> 16);
}

static uint32_t macro_trigger_mask(const macro_slot_t *s) {
    return macro_mask24(s->trigger);
}

static int macro_step_valid(const uint8_t *step) {
    uint32_t mask = macro_mask24(step);
    if (mask & ~MACRO_BUTTON_MASK || mask & MACRO_FORBIDDEN_BITS)
        return 0;
    for (unsigned i = 3u; i < 7u; ++i)
        if ((int8_t)step[i] < -100 || (int8_t)step[i] > 100)
            return 0;
    if (step[7] > 100u || step[8] > 100u || step[9] == 0u)
        return 0;
    return 1;
}

/* Whole-slot validation, CRC included. An erased or half-written slot
 * fails here and is treated as empty by the caller. */
static int macro_slot_valid(const macro_slot_t *s) {
    if (s->version != MACRO_VERSION || s->step_count > MACRO_MAX_STEPS)
        return 0;
    if (s->flags & ~MACRO_FLAG_ENABLED || s->reserved[0] || s->reserved[1])
        return 0;
    uint32_t trigger = macro_trigger_mask(s);
    if (trigger & ~MACRO_BUTTON_MASK || trigger & MACRO_FORBIDDEN_BITS)
        return 0;
    if (s->step_count && !trigger)
        return 0;
    uint32_t stored = (uint32_t)s->crc[0] | ((uint32_t)s->crc[1] << 8) |
                      ((uint32_t)s->crc[2] << 16) | ((uint32_t)s->crc[3] << 24);
    if (stored != macro_crc32((const uint8_t *)s, MACRO_SLOT_BYTES - 4u))
        return 0;
    uint32_t total_ms = 0u;
    for (unsigned i = 0u; i < s->step_count; ++i) {
        if (!macro_step_valid(s->steps[i]))
            return 0;
        total_ms += (uint32_t)s->steps[i][9] * 10u;
    }
    return total_ms <= MACRO_MAX_TOTAL_MS;
}

static void macro_slot_seal(macro_slot_t *s) {
    for (unsigned i = s->step_count; i < MACRO_MAX_STEPS; ++i)
        memset(s->steps[i], 0, MACRO_STEP_BYTES);
    s->reserved[0] = s->reserved[1] = 0u;
    uint32_t crc = macro_crc32((const uint8_t *)s, MACRO_SLOT_BYTES - 4u);
    s->crc[0] = (uint8_t)crc;
    s->crc[1] = (uint8_t)(crc >> 8);
    s->crc[2] = (uint8_t)(crc >> 16);
    s->crc[3] = (uint8_t)(crc >> 24);
}

static void macro_slot_clear(macro_slot_t *s) {
    memset(s, 0, sizeof(*s));
    s->version = MACRO_VERSION;
    macro_slot_seal(s);
}

/* Canonical mask of the physical input, before remapping. Bank and bit
 * tables match a20_remap/a20_turbo in a20_tuning.h. */
static uint32_t macro_physical_mask(const pro_input_t *in) {
    static const uint8_t bank[MACRO_BUTTONS] = {0, 0, 0, 0, 2, 0, 1, 1, 1,
                                                1, 1, 2, 2, 2, 2, 1, 1};
    static const uint8_t mask[MACRO_BUTTONS] = {8, 4,  2, 1, 64, 64, 8,  4, 2,
                                                1, 16, 2, 1, 8,  4,  32, 64};
    uint8_t banks[3] = {in->btn_right, in->btn_shared, in->btn_left};
    uint32_t out = 0u;
    for (unsigned i = 0u; i < MACRO_BUTTONS; ++i)
        if (banks[bank[i]] & mask[i])
            out |= 1u << i;
    return out;
}

typedef struct {
    int8_t active;      /* slot index, -1 idle */
    uint8_t step;
    uint32_t step_end_us;
    uint32_t prev_mask;   /* physical mask last pass, for trigger edges */
    uint8_t prev_shared;  /* btn_shared last pass (Stadia/Assistant) */
} macro_state_t;

static void macro_state_init(macro_state_t *st) {
    st->active = -1;
    st->step = 0u;
    st->step_end_us = 0u;
    st->prev_mask = 0u;
    st->prev_shared = 0u;
}

static int macro_deflected(const pro_input_t *in) {
    const uint16_t axes[4] = {in->lx, in->ly, in->rx, in->ry};
    for (unsigned i = 0u; i < 4u; ++i) {
        int32_t d = (int32_t)axes[i] - 2048;
        if (d > 600 || d < -600)
            return 1;
    }
    return in->lt > 300u || in->rt > 300u;
}

static uint16_t macro_axis(int8_t pct) {
    int32_t v = 2048 + (int32_t)pct * 1344 / 100;
    return (uint16_t)(v < 0 ? 0 : v > 4095 ? 4095 : v);
}

/* One pass of trigger detection, cancellation and output override.
 * `physical` is the pre-remap input, `out` the post-remap report being
 * built. Returns 1 while a macro is playing (for the status light).
 * `locked` refuses new starts; a running macro is cancelled by it. */
static int macro_apply(macro_state_t *st, const macro_slot_t slots[MACRO_SLOTS],
                       const pro_input_t *physical, pro_input_t *out, uint32_t now_us,
                       int switch_profile, int locked) {
    uint32_t phys = macro_physical_mask(physical);
    if (switch_profile) {
        /* The caller position-translates face buttons in the Switch
         * profile; swap back so a trigger names the same printed button
         * in every profile (steps already swap on output below). */
        uint32_t face = phys & 0xFu;
        phys = (phys & ~0xFu) | ((face & 1u) << 1) | ((face & 2u) >> 1) |
               ((face & 4u) << 1) | ((face & 8u) >> 1);
    }
    /* Stadia (btn_shared bit 4) and Assistant (bit 6) are not canonical
     * buttons, so the mask above cannot see them; a fresh press of either
     * cancels, like any other physical input. */
    uint8_t shared = (uint8_t)(physical->btn_shared & 0x50u);
    int gesture_press = (shared & (uint8_t)~st->prev_shared) != 0u;
    if (st->active >= 0) {
        const macro_slot_t *s = &slots[st->active];
        uint32_t fresh = phys & ~st->prev_mask;
        int cancel = locked || gesture_press || (fresh & ~macro_trigger_mask(s)) ||
                     macro_deflected(physical);
        /* Advance on the step schedule, not from now: a stalled loop
         * skips elapsed steps instead of stretching the macro past its
         * validated total duration. */
        while (!cancel && (int32_t)(now_us - st->step_end_us) >= 0) {
            st->step++;
            if (st->step >= s->step_count)
                cancel = 1; /* finished */
            else
                st->step_end_us += (uint32_t)s->steps[st->step][9] * 10000u;
        }
        if (cancel) {
            st->active = -1;
            st->prev_mask = phys;
            st->prev_shared = shared;
            return 0;
        }
        const uint8_t *step = s->steps[st->step];
        static const uint8_t bank[MACRO_BUTTONS] = {0, 0, 0, 0, 2, 0, 1, 1, 1,
                                                    1, 1, 2, 2, 2, 2, 1, 1};
        static const uint8_t mask[MACRO_BUTTONS] = {8, 4,  2, 1, 64, 64, 8,  4, 2,
                                                    1, 16, 2, 1, 8,  4,  32, 64};
        uint8_t banks[3] = {(uint8_t)(out->btn_right & 0x80u), 0u,
                            (uint8_t)(out->btn_left & 0x80u)};
        uint32_t want = macro_mask24(step);
        for (unsigned i = 0u; i < MACRO_BUTTONS; ++i) {
            if (!(want & (1u << i)))
                continue;
            unsigned target = i;
            if (switch_profile && i < 4u)
                target = (i & 1u) ? i - 1u : i + 1u;
            banks[bank[target]] |= mask[target];
        }
        out->lx = macro_axis((int8_t)step[3]);
        out->ly = macro_axis((int8_t)step[4]);
        out->rx = macro_axis((int8_t)step[5]);
        out->ry = macro_axis((int8_t)step[6]);
        out->lt = (uint16_t)((uint32_t)step[7] * 1023u / 100u);
        out->rt = (uint16_t)((uint32_t)step[8] * 1023u / 100u);
        if (out->lt >= 512u)
            banks[2] |= 0x80u;
        if (out->rt >= 512u)
            banks[0] |= 0x80u;
        out->btn_right = banks[0];
        out->btn_shared = banks[1];
        out->btn_left = banks[2];
        st->prev_mask = phys;
        st->prev_shared = shared;
        return 1;
    }
    if (!locked && !gesture_press) {
        for (unsigned i = 0u; i < MACRO_SLOTS; ++i) {
            const macro_slot_t *s = &slots[i];
            if (!(s->flags & MACRO_FLAG_ENABLED) || !s->step_count)
                continue;
            uint32_t trigger = macro_trigger_mask(s);
            if (!trigger || (phys & trigger) != trigger)
                continue;
            if ((st->prev_mask & trigger) == trigger)
                continue; /* chord already held: no retrigger */
            if (phys & ~trigger)
                continue; /* other input already held: do not start over it */
            st->active = (int8_t)i;
            st->step = 0u;
            st->step_end_us = now_us + (uint32_t)s->steps[0][9] * 10000u;
            st->prev_mask = phys;
            st->prev_shared = shared;
            return macro_apply(st, slots, physical, out, now_us, switch_profile, locked);
        }
    }
    st->prev_mask = phys;
    st->prev_shared = shared;
    return 0;
}

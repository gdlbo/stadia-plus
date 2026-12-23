#include <assert.h>
#include <stdint.h>
#include <string.h>
typedef struct {
    uint8_t btn_right, btn_shared, btn_left;
    uint16_t lx, ly, rx, ry, lt, rt;
} pro_input_t;
#include "macro.h"

static pro_input_t neutral(void) {
    pro_input_t in = {.lx = 2048, .ly = 2048, .rx = 2048, .ry = 2048};
    return in;
}

/* Canonical A is btn_right bit 3, B bit 2, Capture btn_shared bit 5. */
static void press_a(pro_input_t *in) {
    in->btn_right |= 8u;
}
static void press_capture(pro_input_t *in) {
    in->btn_shared |= 32u;
}

static macro_slot_t make_slot(void) {
    macro_slot_t s;
    macro_slot_clear(&s);
    s.flags = MACRO_FLAG_ENABLED;
    macro_store_mask24(s.trigger, 1u << 15); /* Capture */
    s.step_count = 2;
    /* Step 0: A + full LT, left stick right, 100 ms. */
    macro_store_mask24(s.steps[0], 1u << 0);
    s.steps[0][3] = 100;
    s.steps[0][7] = 100;
    s.steps[0][9] = 10;
    /* Step 1: B, 50 ms. */
    macro_store_mask24(s.steps[1], 1u << 1);
    s.steps[1][9] = 5;
    macro_slot_seal(&s);
    return s;
}

int main(void) {
    /* CRC32 known vector. */
    assert(macro_crc32((const uint8_t *)"123456789", 9) == 0xCBF43926u);

    macro_slot_t slots[MACRO_SLOTS];
    for (unsigned i = 0; i < MACRO_SLOTS; i++)
        macro_slot_clear(&slots[i]);
    slots[0] = make_slot();
    assert(macro_slot_valid(&slots[0]));
    assert(macro_slot_valid(&slots[1])); /* empty slot is valid */

    /* Corruption, bad version and forbidden trigger bits are rejected. */
    macro_slot_t bad = slots[0];
    bad.steps[0][3] ^= 1u;
    assert(!macro_slot_valid(&bad));
    bad = slots[0];
    bad.version = 2;
    macro_slot_seal(&bad);
    assert(!macro_slot_valid(&bad));
    bad = slots[0];
    macro_store_mask24(bad.trigger, 1u << 16); /* Assistant */
    macro_slot_seal(&bad);
    assert(!macro_slot_valid(&bad));
    bad = slots[0];
    bad.step_count = MACRO_MAX_STEPS + 1;
    macro_slot_seal(&bad);
    assert(!macro_slot_valid(&bad));
    bad = slots[0];
    bad.steps[0][9] = 0; /* zero duration */
    macro_slot_seal(&bad);
    assert(!macro_slot_valid(&bad));

    /* Playback: trigger edge starts, steps advance on time, then ends. */
    macro_state_t st;
    macro_state_init(&st);
    pro_input_t phys = neutral(), out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 0, 0, 0));
    press_capture(&phys);
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 1000, 0, 0));
    assert(out.btn_right & 8u);          /* A */
    assert(out.btn_left & 0x80u);        /* LT digital */
    assert(out.lt == 1023 && out.lx > 3000);
    /* Holding the trigger does not restart or cancel. */
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 50000, 0, 0));
    assert(out.btn_right & 8u);
    /* Releasing the trigger does not cancel. */
    phys = neutral();
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 60000, 0, 0));
    /* Step 1 after 100 ms. */
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 101000, 0, 0));
    assert(out.btn_right & 4u); /* B */
    assert(!(out.btn_right & 8u));
    /* Finished after the second step. */
    out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 200000, 0, 0));

    /* Any other physical press cancels. */
    macro_state_init(&st);
    phys = neutral();
    press_capture(&phys);
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 0, 0, 0));
    press_a(&phys);
    out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 10000, 0, 0));

    /* Stick deflection cancels. */
    macro_state_init(&st);
    phys = neutral();
    press_capture(&phys);
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 0, 0, 0));
    phys.lx = 2048 + 1000;
    out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 10000, 0, 0));

    /* Locked: no start, and a running macro is cancelled. */
    macro_state_init(&st);
    phys = neutral();
    press_capture(&phys);
    out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 0, 0, 1));
    macro_state_init(&st);
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 0, 0, 0));
    out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 10000, 0, 1));

    /* Disabled and empty slots never start. */
    slots[0].flags = 0;
    macro_slot_seal(&slots[0]);
    macro_state_init(&st);
    phys = neutral();
    press_capture(&phys);
    out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 0, 0, 0));

    /* Other input already held prevents a start over it. */
    slots[0] = make_slot();
    macro_state_init(&st);
    phys = neutral();
    press_capture(&phys);
    press_a(&phys);
    out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 0, 0, 0));

    /* Stadia/Assistant press cancels (not canonical buttons). */
    macro_state_init(&st);
    phys = neutral();
    press_capture(&phys);
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 0, 0, 0));
    phys.btn_shared |= 16u; /* Stadia/Home */
    out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 10000, 0, 0));

    /* A stalled loop skips elapsed steps instead of stretching total. */
    macro_state_init(&st);
    phys = neutral();
    press_capture(&phys);
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 0, 0, 0));
    phys = neutral();
    out = neutral();
    assert(!macro_apply(&st, slots, &phys, &out, 10000000, 0, 0));

    /* Switch profile: trigger names the printed button. Capture trigger
     * slot replaced by an A trigger; in Switch the caller reports the
     * printed A at the B position bit, and it must still fire. */
    slots[0] = make_slot();
    macro_store_mask24(slots[0].trigger, 1u << 0); /* A */
    macro_slot_seal(&slots[0]);
    macro_state_init(&st);
    phys = neutral();
    phys.btn_right |= 4u; /* printed A, position-translated */
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 0, 1, 0));

    /* Switch profile swaps face buttons by position (A step -> B bit). */
    slots[0] = make_slot();
    macro_state_init(&st);
    phys = neutral();
    press_capture(&phys);
    out = neutral();
    assert(macro_apply(&st, slots, &phys, &out, 0, 1, 0));
    assert(out.btn_right & 4u);
    assert(!(out.btn_right & 8u));
    return 0;
}

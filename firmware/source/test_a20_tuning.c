#include <assert.h>
#include <stdint.h>
#include <string.h>
enum { PROFILE_SWITCH = 0, PROFILE_STADIA = 2, PROFILE_COUNT = 5 };
typedef struct {
    uint8_t btn_right, btn_shared, btn_left;
    uint16_t lx, ly, rx, ry, lt, rt;
} pro_input_t;
#include "a20_tuning.h"

static int near(int a, int b, int tol) {
    return a > b ? a - b <= tol : b - a <= tol;
}

static void extended_tests(void) {
    const uint32_t span = 1344;
    a20_reset();
    /* Extension defaults and validation. */
    assert(g_a20_tuning[A20_K_TRIG_DIGITAL] == 30 && g_a20_tuning[A20_K_TURBO_RATE] == 10);
    assert(a20_valid(g_a20_tuning));
    assert(!a20_set(A20_K_STICK_FLAGS, 0x20));
    assert(!a20_set(A20_K_TRIG_DIGITAL, 0));
    assert(!a20_set(A20_K_TURBO_RATE, 1));
    assert(!a20_set(A20_K_TURBO + 2, 2));
    assert(!a20_set(A20_K_OUTER, 31));
    assert(!a20_set(A20_K_DZ_SHAPE, 2));
    /* Old records: right stick inherits the single deadzone and curve. */
    uint8_t old[A20_TUNING_SIZE] = {4, 12, 1, 0, 100, 100, 3,  10, 0,  1,  2,  3, 4,
                                    5, 6,  7, 8, 9,   10,  11, 12, 13, 14, 15, 16};
    assert(a20_load(0x30325441u, old, 1u, 1u));
    assert(g_a20_tuning[A20_K_R_DEADZONE] == 12 && g_a20_tuning[A20_K_R_CURVE] == 1);
    assert(g_a20_tuning[A20_K_TRIG_DIGITAL] == 30);
    a20_reset();

    /* Neutral settings pass input through (within travel). */
    pro_input_t in = {.lx = 2048 + 600, .ly = 2048 - 300, .rx = 2048, .ry = 2048};
    a20_sticks(&in, span);
    assert(near(in.lx, 2048 + 600, 1) && near(in.ly, 2048 - 300, 1) && in.rx == 2048 &&
           in.ry == 2048);
    /* Beyond the travel the vector is clamped radially, direction kept. */
    in = (pro_input_t){.lx = 2048 + 2000, .ly = 2048 + 2000, .rx = 2048, .ry = 2048};
    a20_sticks(&in, span);
    assert(near(in.lx - 2048, 950, 2) && near(in.ly - 2048, 950, 2));

    /* Radial deadzone: a diagonal inside the circle is dead, and just outside
     * it the output keeps its direction instead of snapping to an axis. */
    assert(a20_set(A20_K_DEADZONE, 10));
    in = (pro_input_t){.lx = 2048 + 90, .ly = 2048 + 90, .rx = 2048, .ry = 2048};
    a20_sticks(&in, span);
    assert(in.lx == 2048 && in.ly == 2048); /* |v|=127 < 134 */
    in = (pro_input_t){.lx = 2048 + 200, .ly = 2048 + 200, .rx = 2048, .ry = 2048};
    a20_sticks(&in, span);
    assert(in.lx > 2048 && in.lx == in.ly);
    /* Full deflection still reaches the edge. */
    in = (pro_input_t){.lx = 2048 + (int)span, .ly = 2048, .rx = 2048, .ry = 2048};
    a20_sticks(&in, span);
    assert(near(in.lx, 2048 + (int)span, 1));
    /* Per-stick: the right stick has its own deadzone (still 0 here). */
    in = (pro_input_t){.lx = 2048, .ly = 2048, .rx = 2048 + 50, .ry = 2048};
    a20_sticks(&in, span);
    assert(in.rx > 2048);

    /* Outer deadzone: 90 % travel already reads full. */
    assert(a20_set(A20_K_DEADZONE, 0));
    assert(a20_set(A20_K_OUTER, 10));
    in = (pro_input_t){
        .lx = 2048 + (int)(span - span * 10 / 100), .ly = 2048, .rx = 2048, .ry = 2048};
    a20_sticks(&in, span);
    assert(near(in.lx, 2048 + (int)span, 1));
    assert(a20_set(A20_K_OUTER, 0));

    /* Anti-deadzone: the smallest movement past the deadzone jumps to 20 %. */
    assert(a20_set(A20_K_DEADZONE, 5));
    assert(a20_set(A20_K_ANTI, 20));
    in = (pro_input_t){.lx = 2048 + 70, .ly = 2048, .rx = 2048, .ry = 2048};
    a20_sticks(&in, span);
    assert(in.lx - 2048 >= (int)(span * 20 / 100));
    assert(a20_set(A20_K_DEADZONE, 0));
    assert(a20_set(A20_K_ANTI, 0));

    /* Square (per-axis) mode keeps axes independent. */
    assert(a20_set(A20_K_DZ_SHAPE, 1));
    assert(a20_set(A20_K_DEADZONE, 10));
    in = (pro_input_t){.lx = 2048 + 200, .ly = 2048 + 50, .rx = 2048, .ry = 2048};
    a20_sticks(&in, span);
    assert(in.lx > 2048 && in.ly == 2048);
    assert(a20_set(A20_K_DZ_SHAPE, 0));
    assert(a20_set(A20_K_DEADZONE, 0));

    /* Invert and swap. */
    assert(a20_set(A20_K_STICK_FLAGS, 2u | 16u));
    in = (pro_input_t){.lx = 2048 + 100, .ly = 2048 + 40, .rx = 2048 - 300, .ry = 2048 + 200};
    a20_sticks(&in, span);
    assert(near(in.lx, 2048 - 300, 1) && near(in.ly, 2048 - 200, 1)); /* swapped, LY inverted */
    assert(near(in.rx, 2048 + 100, 1) && near(in.ry, 2048 + 40, 1));
    assert(a20_set(A20_K_STICK_FLAGS, 0));

    /* Digital trigger press point with release hysteresis. */
    assert(a20_trigger_digital(300, 0) == 0 && a20_trigger_digital(310, 0) == 1);
    assert(a20_trigger_digital(250, 1) == 1 && a20_trigger_digital(200, 1) == 0);
    assert(a20_set(A20_K_TRIG_DIGITAL, 2));
    assert(a20_trigger_digital(25, 0) == 1);
    assert(a20_set(A20_K_TRIG_DIGITAL, 30));

    /* Turbo toggles A (canonical 0) at the configured rate; B is untouched. */
    assert(a20_set(A20_K_TURBO, 1));
    assert(a20_set(A20_K_TURBO_RATE, 10));
    pro_input_t b = {.btn_right = 8 | 4};
    a20_turbo(&b, 10000, PROFILE_STADIA);
    assert(b.btn_right == (8 | 4)); /* first half: pressed */
    b = (pro_input_t){.btn_right = 8 | 4};
    a20_turbo(&b, 60000, PROFILE_STADIA);
    assert(b.btn_right == 4); /* second half: released */
    assert(a20_set(A20_K_TURBO, 0));

    /* Range calibration. */
    a20_range_capture_t cap;
    a20_range_t range = {0};
    a20_range_capture_start(&cap);
    for (unsigned a = 0; a < 4; ++a) {
        a20_range_capture_sample(&cap, a, -1000);
        a20_range_capture_sample(&cap, a, 1100);
    }
    assert(a20_range_capture_finish(&cap, &range) && range.valid && range.pos[0] == 1100);
    /* Calibrated extents shrink by 3%, so the captured extreme overshoots
     * full scale and saturates downstream instead of landing exactly on it. */
    assert(a20_range_scale(&range, 0, 1100, span) > (int32_t)span);
    assert(a20_range_scale(&range, 0, -500, span) == -(int32_t)(500 * span / 970));
    /* Without calibration the assumed travel scales the short side of a
     * real stick (~1130 counts) past full scale in both directions. */
    a20_range_t uncalibrated = {0};
    assert(a20_range_scale(&uncalibrated, 2, 1130, span) >= (int32_t)span);
    assert(a20_range_scale(&uncalibrated, 2, -1290, span) <= -(int32_t)span);
    assert(a20_range_scale(&uncalibrated, 2, 0, span) == 0);
    a20_range_capture_start(&cap);
    a20_range_capture_sample(&cap, 0, -1000);
    assert(!a20_range_capture_finish(&cap, &range)); /* other axes never moved */
    a20_range_record_t rec;
    a20_range_store(&rec, &range);
    rec.crc = 77;
    a20_range_t back = {0};
    assert(a20_range_load(&back, &rec, 77) && a20_range_equal(&back, &range));
    assert(!a20_range_load(&back, &rec, 78));
    /* Recentering shifts extents: centre moves -79, so a 1290/1132 range
     * becomes symmetric 1211/1211 instead of leaving the left side short. */
    {
        a20_range_t shifted = {.neg = {1290, 1000, 1000, 1000},
                               .pos = {1132, 1000, 1000, 1000},
                               .valid = 1};
        const uint16_t old_c[4] = {2048, 2048, 2048, 2048};
        const uint16_t new_c[4] = {1969, 2048, 2048, 2048};
        a20_range_recenter(&shifted, old_c, new_c);
        assert(shifted.valid && shifted.neg[0] == 1211 && shifted.pos[0] == 1211);
    }
    a20_reset();
}

static void schema_v2_tests(void) {
    const uint32_t span = 1344;
    a20_reset();
    /* Defaults: linear exponents, new modes off, record valid whole. */
    assert(g_a20_tuning[A20_K_L_EXPONENT] == 16 && g_a20_tuning[A20_K_RT_EXPONENT] == 16);
    assert(g_a20_tuning[A20_K_SOCD] == 0 && g_a20_tuning[A20_K_LED_PATTERN] == 0);
    assert(g_a20_tuning[A20_K_TRIG_HAIR] == 0 && a20_valid(g_a20_tuning));
    /* Validation bounds, including the exponent floor and reserved key. */
    assert(!a20_set(A20_K_L_EXPONENT, 7));
    assert(!a20_set(A20_K_L_EXPONENT, 49));
    assert(a20_set(A20_K_L_EXPONENT, 8) && a20_set(A20_K_L_EXPONENT, 48));
    assert(a20_set(A20_K_L_EXPONENT, 16));
    assert(!a20_set(A20_K_R_OUTER, 31) && !a20_set(A20_K_R_ANTI, 41));
    assert(!a20_set(A20_K_R_DZ_SHAPE, 2) && !a20_set(A20_K_TRIG_HAIR, 4));
    assert(!a20_set(A20_K_SOCD, 4) && !a20_set(A20_K_LED_PATTERN, 7));
    assert(!a20_set(A20_K_R_TRIG_DIGITAL, 0) && !a20_set(A20_K_V2_RESERVED, 1));
    assert(a20_set(A20_K_R_TRIG_LO, 50));
    assert(!a20_set(A20_K_R_TRIG_HI, 50)); /* stop must stay past deadzone */
    assert(a20_set(A20_K_R_TRIG_HI, 60));
    a20_reset();

    /* Migration: a v1 record's shared values become the right side's own. */
    uint8_t rec[A20_TUNING_SIZE] = {A20_DEFAULT_VALUES};
    rec[A20_K_OUTER] = 12;
    rec[A20_K_ANTI] = 9;
    rec[A20_K_DZ_SHAPE] = 1;
    rec[A20_K_TRIG_LO] = 5;
    rec[A20_K_TRIG_HI] = 80;
    rec[A20_K_TRIG_DIGITAL] = 45;
    a20_v2_defaults(rec);
    assert(rec[A20_K_R_OUTER] == 12 && rec[A20_K_R_ANTI] == 9 && rec[A20_K_R_DZ_SHAPE] == 1);
    assert(rec[A20_K_R_TRIG_LO] == 5 && rec[A20_K_R_TRIG_HI] == 80);
    assert(rec[A20_K_R_TRIG_DIGITAL] == 45 && rec[A20_K_L_EXPONENT] == 16);
    assert(a20_valid(rec));
    /* A damaged v2 tail is rejected as a whole. */
    rec[A20_K_SOCD] = 9;
    assert(!a20_v2_valid(rec + A20_V1_SIZE) && !a20_valid(rec));
    a20_reset();

    /* Exponent shape: exact ends, known midpoints, monotonic. */
    assert(a20_pow_shape(0, span, 8) == 0 && a20_pow_shape(span, span, 8) == span);
    assert(a20_pow_shape(0, span, 48) == 0 && a20_pow_shape(span, span, 48) == span);
    assert(near((int)a20_pow_shape(span / 4, span, 8), (int)span / 2, 2));  /* sqrt */
    assert(near((int)a20_pow_shape(span / 2, span, 32), (int)span / 4, 2)); /* square */
    assert(near((int)a20_pow_shape(span / 2, span, 48), (int)span / 8, 2)); /* cube */
    assert(a20_pow_shape(span / 2, span, 16) == span / 2);
    for (unsigned e = 8; e <= 48; e += 5) {
        uint32_t prev = 0;
        for (uint32_t x = 0; x <= span; x += 37) {
            uint32_t y = a20_pow_shape(x, span, (uint8_t)e);
            assert(y >= prev && y <= span);
            prev = y;
        }
    }
    /* Exponent 1.00 keeps the curve preset; another exponent replaces it. */
    assert(a20_shape(span / 2, span, 1, 16) == span / 4);
    assert(near((int)a20_shape(span / 2, span, 1, 8), (int)(span * 0.7071), 3));

    /* Per-stick outer/anti/shape/exponent act independently. */
    assert(a20_set(A20_K_R_OUTER, 50 - 20)); /* 30: full at 70 % travel */
    pro_input_t in = {.lx = 2048 + (int)(span * 70 / 100),
                      .ly = 2048,
                      .rx = 2048 + (int)(span * 70 / 100),
                      .ry = 2048};
    a20_sticks(&in, span);
    assert(in.lx - 2048 < (int)span - 100);          /* left: no outer zone */
    assert(near(in.rx - 2048, (int)span, 3));        /* right: saturated */
    a20_reset();
    assert(a20_set(A20_K_R_EXPONENT, 32));
    in = (pro_input_t){.lx = 2048 + (int)span / 2, .ly = 2048, .rx = 2048 + (int)span / 2, .ry = 2048};
    a20_sticks(&in, span);
    assert(near(in.lx - 2048, (int)span / 2, 1));
    assert(near(in.rx - 2048, (int)span / 4, 2));
    a20_reset();
    assert(a20_set(A20_K_R_DZ_SHAPE, 1));
    assert(a20_set(A20_K_R_DEADZONE, 10));
    in = (pro_input_t){.lx = 2048, .ly = 2048, .rx = 2048 + 200, .ry = 2048 + 50};
    a20_sticks(&in, span);
    assert(in.rx > 2048 && in.ry == 2048); /* right square, left radial */
    a20_reset();

    /* Per-trigger deadzone, software stop and curve. */
    assert(a20_trigger_ex(0, 10, 50, 16) == 0);
    assert(a20_trigger_ex(102, 10, 50, 16) == 0);       /* at the deadzone */
    assert(a20_trigger_ex(511, 10, 50, 16) == 1023);    /* at the stop */
    assert(a20_trigger_ex(1023, 10, 50, 16) == 1023);
    assert(near(a20_trigger_ex(306, 10, 50, 16), 511, 3));
    assert(a20_trigger_ex(306, 10, 50, 32) < 300);      /* exponent bends down */
    assert(a20_trigger_ex(306, 10, 50, 8) > 700);       /* and up */
    /* Hair trigger snaps at the press point, releases at two thirds. */
    uint8_t latched = 0;
    assert(a20_hair_trigger(200, 30, &latched) == 0 && !latched);
    assert(a20_hair_trigger(400, 30, &latched) == 1023 && latched);
    assert(a20_hair_trigger(250, 30, &latched) == 1023 && latched);
    assert(a20_hair_trigger(150, 30, &latched) == 0 && !latched);

    /* SOCD modes. Bits: Down 1, Up 2, Right 4, Left 8. */
    a20_socd_t socd = {0};
    pro_input_t d = {.btn_left = 1 | 2 | 64};
    assert(a20_set(A20_K_SOCD, 0));
    a20_socd(&d, &socd);
    assert(d.btn_left == (1 | 2 | 64)); /* off: both pass, L untouched */
    assert(a20_set(A20_K_SOCD, 1));
    d = (pro_input_t){.btn_left = 1 | 2 | 4 | 8};
    a20_socd(&d, &socd);
    assert(d.btn_left == 0); /* neutral */
    d = (pro_input_t){.btn_left = 2 | 4};
    a20_socd(&d, &socd);
    assert(d.btn_left == (2 | 4)); /* no conflict, no change */
    assert(a20_set(A20_K_SOCD, 3));
    d = (pro_input_t){.btn_left = 1 | 2 | 4 | 8};
    a20_socd(&d, &socd);
    assert(d.btn_left == 2); /* up wins, horizontal neutral */
    /* Last input: press order decides, release falls back. */
    assert(a20_set(A20_K_SOCD, 2));
    socd = (a20_socd_t){0};
    d = (pro_input_t){.btn_left = 8};
    a20_socd(&d, &socd);
    assert(d.btn_left == 8);
    d = (pro_input_t){.btn_left = 8 | 4};
    a20_socd(&d, &socd);
    assert(d.btn_left == 4); /* Right pressed last */
    d = (pro_input_t){.btn_left = 8 | 4};
    a20_socd(&d, &socd);
    assert(d.btn_left == 4); /* held: winner sticks */
    d = (pro_input_t){.btn_left = 8};
    a20_socd(&d, &socd);
    assert(d.btn_left == 8); /* Right released: Left again */
    d = (pro_input_t){.btn_left = 1};
    a20_socd(&d, &socd);
    assert(d.btn_left == 1);
    d = (pro_input_t){.btn_left = 1 | 2};
    a20_socd(&d, &socd);
    assert(d.btn_left == 2);
    d = (pro_input_t){.btn_left = 0};
    a20_socd(&d, &socd);
    assert(d.btn_left == 0);
    /* Both at once from rest: no winner until one is re-pressed. */
    d = (pro_input_t){.btn_left = 4 | 8};
    a20_socd(&d, &socd);
    assert(d.btn_left == 0);
    d = (pro_input_t){.btn_left = 4};
    a20_socd(&d, &socd);
    assert(d.btn_left == 4);
    a20_reset();
}

int main(void) {
    const uint8_t defaults[A20_TUNING_SIZE] = {A20_DEFAULT_VALUES};
    assert(!memcmp(g_a20_tuning, defaults, 25));
    assert(a20_valid(defaults));
    uint8_t erased[25];
    memset(erased, 0xff, sizeof erased);
    assert(!a20_valid(erased)); /* An erased legacy extension cannot be applied. */
    assert(!a20_load(0xffffffffu, erased, 0xffffffffu, 0u));
    assert(!memcmp(g_a20_tuning, defaults, 25));
    uint8_t saved[25];
    memcpy(saved, defaults, 25);
    saved[0] = 1;
    assert(!a20_load(0x30325441u, saved, 1u, 2u));
    assert(a20_load(0x30325441u, saved, 1u, 1u));
    assert(g_a20_tuning[0] == 1);
    assert(a20_load(0x30325441u, defaults, 1u, 1u));
    assert(!a20_set(1, 41));
    assert(!a20_set(4, 0));
    assert(a20_set(3, 75));
    assert(!a20_set(4, 75));
    assert(a20_set(4, 80));
    assert(a20_trigger_ex(0, 75, 80, 16) == 0 && a20_trigger_ex(1023, 75, 80, 16) == 1023);
    assert(a20_set(3, 0));
    assert(a20_set(4, 100));
    assert(a20_set(1, 40));
    assert(a20_set(2, 1));
    assert(a20_set(2, 2));
    assert(a20_set(1, 0));
    assert(a20_set(2, 0));
    pro_input_t p = {.btn_right = 8, .btn_shared = 2, .btn_left = 64};
    a20_remap(&p, PROFILE_STADIA);
    assert(p.btn_right == 8 && p.btn_shared == 2 && p.btn_left == 64);
    p = (pro_input_t){.btn_right = 4};
    a20_remap(&p, PROFILE_SWITCH);
    assert(p.btn_right == 4);
    assert(a20_set(8, 1));
    p = (pro_input_t){.btn_right = 12};
    a20_remap(&p, PROFILE_STADIA);
    assert(p.btn_right == 4); /* Both A and B may target B. */
    assert(!a20_set(8, 17));
    a20_reset();
    assert(!memcmp(g_a20_tuning, defaults, 25));
    a20_reset_profiles();
    a20_profile_select(1);
    assert(a20_set(1, 12));
    a20_profile_store_live(1);
    a20_profile_select(0);
    assert(g_a20_tuning[1] == 0);
    a20_profile_select(1);
    assert(g_a20_tuning[1] == 12);
    a20_reset_profiles();
    a20_profile_select(1);
    assert(!memcmp(g_a20_tuning, defaults, 25));
    extended_tests();
    schema_v2_tests();
    return 0;
}

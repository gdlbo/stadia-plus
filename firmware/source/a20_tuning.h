#pragma once
#include <stdint.h>

/* Build identifier "<version>+<commit>.<UTC time>", for example
 * "0.1.0+1a2b3c4.20261221T1430Z". tools/build.ps1 writes build/build_id.h with
 * the real value; a plain `make` falls back to a development identifier.
 * Only printable ASCII without spaces, at most 56 characters (one HID reply). */
#ifndef STADIA_BUILD_ID
#if defined(__has_include)
#if __has_include("build_id.h")
#include "build_id.h"
#endif
#endif
#endif
#ifndef STADIA_BUILD_ID
#define STADIA_BUILD_ID "0.0.0+dev.00000000T0000Z"
#endif
_Static_assert(sizeof(STADIA_BUILD_ID) <= 57, "STADIA_BUILD_ID must fit one HID reply");

#define STADIA_BUILD_STAMP_MARKER "@STADIA-BUILD@"
/* Marker + identifier kept verbatim in the image so host tools can read the
 * version and build time of a .bin before it is flashed. */
__attribute__((used, section(".rodata.buildstamp"))) const char stadia_build_stamp[] =
    STADIA_BUILD_STAMP_MARKER STADIA_BUILD_ID;

/* Tuning record keys. 0..24 are the original record (A20_BASE_SIZE): legacy
 * ops 0x21/0x22/0x26 and the old NVM fields carry exactly these. 25..35 is
 * the first extension, read and written whole with ops 0x28/0x29 (CAP bit 5);
 * those ops keep the 36-key size so older apps keep working. 36.. is the
 * second extension (schema v2), carried by ops 0x2D/0x2E (CAP bit 10) and its
 * own versioned NVM record. Keys 27/28/31 and 3/4/30 describe the left
 * stick and LT; the v2 keys give the right stick and RT their own values. */
enum {
    A20_K_LED = 0,
    A20_K_DEADZONE = 1,
    A20_K_CURVE = 2,
    A20_K_TRIG_LO = 3,
    A20_K_TRIG_HI = 4,
    A20_K_RUMBLE = 5,
    A20_K_IDLE = 6,
    A20_K_IDLE_LINKED = 7,
    A20_K_REMAP = 8,
    A20_K_R_DEADZONE = 25,   /* right stick deadzone, % of travel (0..40) */
    A20_K_R_CURVE = 26,      /* right stick curve (0 linear, 1 precise, 2 fast) */
    A20_K_OUTER = 27,        /* outer deadzone: last % of travel reads 100 (0..30) */
    A20_K_ANTI = 28,         /* anti-deadzone: output starts at this % (0..40) */
    A20_K_STICK_FLAGS = 29,  /* bit0..3 invert LX LY RX RY, bit4 swap sticks */
    A20_K_TRIG_DIGITAL = 30, /* LT/RT digital press point, % of travel (1..100) */
    A20_K_DZ_SHAPE = 31,     /* 0 radial (round), 1 per axis (square) */
    A20_K_TURBO = 32,        /* 3 bytes: bit per output button (A20_BUTTONS) */
    A20_K_TURBO_RATE = 35,   /* turbo presses per second (2..30) */
    A20_K_R_OUTER = 36,      /* right stick outer deadzone, % (0..30) */
    A20_K_R_ANTI = 37,       /* right stick anti-deadzone, % (0..40) */
    A20_K_R_DZ_SHAPE = 38,   /* right stick deadzone shape, as key 31 */
    A20_K_L_EXPONENT = 39,   /* left stick exponent x16 (8..48 = 0.50..3.00) */
    A20_K_R_EXPONENT = 40,   /* right stick exponent x16 */
    A20_K_R_TRIG_LO = 41,    /* RT deadzone, % of travel (0..99) */
    A20_K_R_TRIG_HI = 42,    /* RT software stop, % of travel (1..100) */
    A20_K_LT_EXPONENT = 43,  /* LT curve exponent x16 (8..48) */
    A20_K_RT_EXPONENT = 44,  /* RT curve exponent x16 */
    A20_K_TRIG_HAIR = 45,    /* hair trigger bits: 1 LT, 2 RT */
    A20_K_SOCD = 46,         /* 0 off, 1 neutral, 2 last input, 3 up priority */
    A20_K_LED_PATTERN = 47,  /* status LED pattern, see led_control.h */
    A20_K_R_TRIG_DIGITAL = 48, /* RT digital press point, % (1..100) */
    A20_K_V2_RESERVED = 49,  /* must stay 0 in schema v2 */
};
enum {
    A20_BASE_SIZE = 25,
    A20_EXT_SIZE = 11,
    A20_V1_SIZE = A20_BASE_SIZE + A20_EXT_SIZE,
    A20_V2_SIZE = 14,
    A20_TUNING_SIZE = A20_V1_SIZE + A20_V2_SIZE,
    A20_BUTTONS = 17,
    A20_EXPONENT_MIN = 8,
    A20_EXPONENT_LINEAR = 16,
    A20_EXPONENT_MAX = 48
};
#define A20_STICK_FLAGS_MASK 0x1Fu
#define A20_EXT_DEFAULT_VALUES 0, 0, 0, 0, 0, 30, 0, 0, 0, 0, 10
#define A20_V2_DEFAULT_VALUES 0, 0, 0, 16, 16, 0, 100, 16, 16, 0, 0, 0, 30, 0
#define A20_DEFAULT_VALUES                                                                         \
    4, 0, 0, 0, 100, 100, 3, 10, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,         \
        A20_EXT_DEFAULT_VALUES, A20_V2_DEFAULT_VALUES
static uint8_t g_a20_tuning[A20_TUNING_SIZE] = {A20_DEFAULT_VALUES};
/* Each profile owns a committed tuning record. The live legacy-sized array
 * remains the hot-path view for existing input processing. */
static uint8_t g_a20_profile_tuning[PROFILE_COUNT][A20_TUNING_SIZE] = {
    [0 ... PROFILE_COUNT - 1] = {A20_DEFAULT_VALUES}};
static uint8_t g_a20_committed_profiles[PROFILE_COUNT][A20_TUNING_SIZE] = {
    [0 ... PROFILE_COUNT - 1] = {A20_DEFAULT_VALUES}};
static uint8_t g_a20_profile_records_valid;

static void a20_profile_select(uint8_t profile) {
    if (profile >= PROFILE_COUNT)
        return;
    for (unsigned i = 0; i < A20_TUNING_SIZE; ++i) {
        g_a20_tuning[i] = g_a20_profile_tuning[profile][i];
    }
}

static void a20_profile_store_live(uint8_t profile) {
    if (profile >= PROFILE_COUNT)
        return;
    for (unsigned i = 0; i < A20_TUNING_SIZE; ++i) {
        g_a20_profile_tuning[profile][i] = g_a20_tuning[i];
    }
}
typedef struct {
    uint8_t tuning[A20_TUNING_SIZE];
    uint16_t centers[4]; /* RX, RY, LX, LY, matching ADC order */
    uint8_t centers_valid;
} a20_snapshot_t;
static a20_snapshot_t g_a20_committed = {.tuning = {A20_DEFAULT_VALUES}};

static void a20_snapshot_live(a20_snapshot_t *dst, const uint16_t centers[4],
                              uint8_t centers_valid) {
    for (unsigned i = 0; i < A20_TUNING_SIZE; ++i)
        dst->tuning[i] = g_a20_tuning[i];
    dst->centers_valid = centers_valid ? 1u : 0u;
    for (unsigned i = 0; i < 4; ++i)
        dst->centers[i] = centers_valid ? centers[i] : 0u;
}

typedef struct {
    uint32_t magic;
    uint16_t centers[4];
    uint8_t valid, reserved[3];
    uint32_t crc;
} a20_centers_record_t;

static int a20_centers_valid(const a20_centers_record_t *r, uint32_t crc) {
    if (r->magic != 0x314c4143u || r->crc != crc || r->valid > 1u)
        return 0;
    for (unsigned i = 0; i < 4; ++i)
        if (r->centers[i] > 4095u)
            return 0;
    return 1;
}

/* Stick range calibration: how far each axis really travels from its centre
 * in each direction (raw ADC counts), so worn or tight sticks still reach full
 * deflection. Axis order RX, RY, LX, LY like the centres. */
typedef struct {
    uint16_t neg[4], pos[4];
    uint8_t valid;
} a20_range_t;
typedef struct {
    uint32_t magic;
    uint16_t neg[4], pos[4];
    uint8_t valid, reserved[3];
    uint32_t crc;
} a20_range_record_t;
#define A20_RANGE_MIN 300u
#define A20_RANGE_MAX 2047u
/* Assumed one-way travel (raw counts) until the player runs range
 * calibration. The normalized full scale is 1344 counts, but a Stadia
 * stick only travels about 1210 counts each way from its mechanical
 * centre, and the rest position can sit ~80 counts off that centre, so
 * the short side may only reach ~1130 counts from the recorded centre.
 * Scaling the raw delta by span/1120 lets both cardinals saturate
 * without calibration; a calibrated range replaces this per direction. */
#define A20_RANGE_DEFAULT_EXTENT 1120u
static a20_range_t g_stick_range, g_stick_range_committed;

static int a20_range_extent_ok(uint16_t v) {
    return v >= A20_RANGE_MIN && v <= A20_RANGE_MAX;
}

static void a20_range_store(a20_range_record_t *r, const a20_range_t *v) {
    r->magic = 0x474e4152u; /* "RANG" */
    for (unsigned i = 0; i < 4; ++i) {
        r->neg[i] = v->neg[i];
        r->pos[i] = v->pos[i];
    }
    r->valid = v->valid ? 1u : 0u;
    r->reserved[0] = r->reserved[1] = r->reserved[2] = 0u;
}

static int a20_range_load(a20_range_t *dst, const a20_range_record_t *r, uint32_t crc) {
    if (r->magic != 0x474e4152u || r->crc != crc || r->valid != 1u)
        return 0;
    for (unsigned i = 0; i < 4; ++i)
        if (!a20_range_extent_ok(r->neg[i]) || !a20_range_extent_ok(r->pos[i]))
            return 0;
    for (unsigned i = 0; i < 4; ++i) {
        dst->neg[i] = r->neg[i];
        dst->pos[i] = r->pos[i];
    }
    dst->valid = 1u;
    return 1;
}

/* Scale a centred delta so the extreme lands on span. A calibrated
 * extent is shrunk by 3% so full deflection saturates without having to
 * reproduce the exact hardest push from calibration; without a
 * calibration the assumed travel above is used for every direction. */
static int32_t a20_range_scale(const a20_range_t *r, unsigned axis, int32_t d, uint32_t span) {
    if (axis >= 4u)
        return d;
    uint32_t extent = A20_RANGE_DEFAULT_EXTENT;
    if (r->valid) {
        extent = (d < 0 ? r->neg[axis] : r->pos[axis]) * 97u / 100u;
        if (extent < A20_RANGE_MIN)
            extent = A20_RANGE_MIN;
    }
    return (int32_t)((int64_t)d * (int32_t)span / (int32_t)extent);
}

/* Live capture while the player rotates both sticks. */
typedef struct {
    uint16_t neg[4], pos[4];
    uint8_t active;
} a20_range_capture_t;
static a20_range_capture_t g_range_capture;

static void a20_range_capture_start(a20_range_capture_t *c) {
    for (unsigned i = 0; i < 4; ++i)
        c->neg[i] = c->pos[i] = 0u;
    c->active = 1u;
}

static void a20_range_capture_sample(a20_range_capture_t *c, unsigned axis, int32_t d) {
    if (!c->active || axis >= 4u)
        return;
    uint32_t m = (uint32_t)(d < 0 ? -d : d);
    if (m > A20_RANGE_MAX)
        m = A20_RANGE_MAX;
    if (d < 0 && m > c->neg[axis])
        c->neg[axis] = (uint16_t)m;
    if (d > 0 && m > c->pos[axis])
        c->pos[axis] = (uint16_t)m;
}

/* Ends the capture; succeeds only when every direction moved far enough. */
static int a20_range_capture_finish(a20_range_capture_t *c, a20_range_t *out) {
    c->active = 0u;
    for (unsigned i = 0; i < 4; ++i)
        if (!a20_range_extent_ok(c->neg[i]) || !a20_range_extent_ok(c->pos[i]))
            return 0;
    for (unsigned i = 0; i < 4; ++i) {
        out->neg[i] = c->neg[i];
        out->pos[i] = c->pos[i];
    }
    out->valid = 1u;
    return 1;
}

/* Extents are deltas from the centre they were captured against. When the
 * centre moves by delta, the negative extent grows by delta and the
 * positive one shrinks by it; without this, recalibrating the centre
 * after the range leaves one side unable to reach full deflection.
 * Extents that fall outside the plausible window invalidate the range. */
static void a20_range_recenter(a20_range_t *r, const uint16_t old_centers[4],
                               const uint16_t new_centers[4]) {
    if (!r->valid)
        return;
    for (unsigned i = 0; i < 4; ++i) {
        int32_t delta = (int32_t)new_centers[i] - (int32_t)old_centers[i];
        int32_t neg = (int32_t)r->neg[i] + delta;
        int32_t pos = (int32_t)r->pos[i] - delta;
        if (neg < (int32_t)A20_RANGE_MIN || neg > (int32_t)A20_RANGE_MAX ||
            pos < (int32_t)A20_RANGE_MIN || pos > (int32_t)A20_RANGE_MAX) {
            r->valid = 0u;
            return;
        }
        r->neg[i] = (uint16_t)neg;
        r->pos[i] = (uint16_t)pos;
    }
}

static int a20_range_equal(const a20_range_t *a, const a20_range_t *b) {
    if (a->valid != b->valid)
        return 0;
    if (!a->valid)
        return 1;
    for (unsigned i = 0; i < 4; ++i)
        if (a->neg[i] != b->neg[i] || a->pos[i] != b->pos[i])
            return 0;
    return 1;
}

static void a20_restore_centers(uint16_t idle[6], uint16_t centers[4], uint8_t valid) {
    for (unsigned i = 0; i < 4; ++i) {
        if (valid)
            idle[i] = centers[i];
        else
            centers[i] = idle[i];
    }
}

static void a20_capture_baseline(uint16_t baseline[4], const uint16_t idle[6]) {
    for (unsigned i = 0; i < 4; ++i)
        baseline[i] = idle[i];
}

static void a20_reset_centers(uint16_t idle[6], uint16_t centers[4], const uint16_t baseline[4]) {
    for (unsigned i = 0; i < 4; ++i)
        idle[i] = centers[i] = baseline[i];
}
static void a20_reset(void) {
    static const uint8_t defaults[A20_TUNING_SIZE] = {A20_DEFAULT_VALUES};
    for (unsigned i = 0; i < A20_TUNING_SIZE; ++i)
        g_a20_tuning[i] = defaults[i];
}

static void a20_reset_profiles(void) {
    static const uint8_t defaults[A20_TUNING_SIZE] = {A20_DEFAULT_VALUES};
    for (unsigned profile = 0; profile < PROFILE_COUNT; ++profile) {
        for (unsigned i = 0; i < A20_TUNING_SIZE; ++i) {
            g_a20_profile_tuning[profile][i] = defaults[i];
            g_a20_committed_profiles[profile][i] = defaults[i];
        }
    }
    g_a20_profile_records_valid = 0u;
}

static int a20_base_valid(const uint8_t *v) {
    if (v[0] > 4 || v[1] > 40 || v[2] > 2 || v[3] > 99 || v[4] < 1 || v[4] > 100 || v[3] >= v[4] ||
        v[5] > 100 || v[6] > 60 || v[7] > 60)
        return 0;
    for (unsigned i = 8; i < A20_BASE_SIZE; ++i)
        if (v[i] >= A20_BUTTONS)
            return 0;
    return 1;
}

/* Extension bytes as stored (key - A20_BASE_SIZE). */
static int a20_ext_valid(const uint8_t *e) {
    return e[0] <= 40 && e[1] <= 2 && e[2] <= 30 && e[3] <= 40 && e[4] <= A20_STICK_FLAGS_MASK &&
           e[5] >= 1 && e[5] <= 100 && e[6] <= 1 && e[9] <= ((1u << (A20_BUTTONS - 16)) - 1u) &&
           e[10] >= 2 && e[10] <= 30;
}

/* Schema v2 bytes as stored (key - A20_V1_SIZE). */
static int a20_v2_valid(const uint8_t *e) {
    return e[0] <= 30 && e[1] <= 40 && e[2] <= 1 && e[3] >= A20_EXPONENT_MIN &&
           e[3] <= A20_EXPONENT_MAX && e[4] >= A20_EXPONENT_MIN && e[4] <= A20_EXPONENT_MAX &&
           e[5] <= 99 && e[6] >= 1 && e[6] <= 100 && e[5] < e[6] && e[7] >= A20_EXPONENT_MIN &&
           e[7] <= A20_EXPONENT_MAX && e[8] >= A20_EXPONENT_MIN && e[8] <= A20_EXPONENT_MAX &&
           e[9] <= 3 && e[10] <= 3 && e[11] <= 6 && e[12] >= 1 && e[12] <= 100 && e[13] == 0;
}

static int a20_valid(const uint8_t *v) {
    return a20_base_valid(v) && a20_ext_valid(v + A20_BASE_SIZE) && a20_v2_valid(v + A20_V1_SIZE);
}

/* Records saved before schema v2: the right stick and RT inherit the values
 * that used to be shared, exponents stay linear and the new modes stay off,
 * so the pad behaves exactly as it did before the update. */
static void a20_v2_defaults(uint8_t *v) {
    static const uint8_t ext[A20_V2_SIZE] = {A20_V2_DEFAULT_VALUES};
    for (unsigned i = 0; i < A20_V2_SIZE; ++i)
        v[A20_V1_SIZE + i] = ext[i];
    v[A20_K_R_OUTER] = v[A20_K_OUTER];
    v[A20_K_R_ANTI] = v[A20_K_ANTI];
    v[A20_K_R_DZ_SHAPE] = v[A20_K_DZ_SHAPE];
    v[A20_K_R_TRIG_LO] = v[A20_K_TRIG_LO];
    v[A20_K_R_TRIG_HI] = v[A20_K_TRIG_HI];
    v[A20_K_R_TRIG_DIGITAL] = v[A20_K_TRIG_DIGITAL];
}

/* Records saved before the extension existed get extension defaults, with the
 * right stick inheriting the single deadzone and curve of the old record. */
static void a20_ext_defaults(uint8_t *v) {
    static const uint8_t ext[A20_EXT_SIZE] = {A20_EXT_DEFAULT_VALUES};
    for (unsigned i = 0; i < A20_EXT_SIZE; ++i)
        v[A20_BASE_SIZE + i] = ext[i];
    v[A20_K_R_DEADZONE] = v[A20_K_DEADZONE];
    v[A20_K_R_CURVE] = v[A20_K_CURVE];
    a20_v2_defaults(v);
}

static int a20_set(uint8_t key, uint8_t value) {
    if (key >= A20_TUNING_SIZE)
        return 0;
    uint8_t old = g_a20_tuning[key];
    g_a20_tuning[key] = value;
    if (!a20_valid(g_a20_tuning)) {
        g_a20_tuning[key] = old;
        return 0;
    }
    return 1;
}

/* The extension follows the old record unchanged; absent or damaged data must
 * leave defaults intact without preventing restoration of the old record. */
static int a20_load(uint32_t magic, const uint8_t *data, uint32_t stored_crc,
                    uint32_t calculated_crc) {
    if (magic != 0x30325441u || stored_crc != calculated_crc || !a20_base_valid(data))
        return 0;
    for (unsigned i = 0; i < A20_BASE_SIZE; ++i)
        g_a20_tuning[i] = data[i];
    a20_ext_defaults(g_a20_tuning);
    return 1;
}

static uint32_t a20_isqrt(uint32_t v) {
    uint32_t r = 0u, bit = 1u << 30;
    while (bit > v)
        bit >>= 2;
    while (bit) {
        if (v >= r + bit) {
            v -= r + bit;
            r = (r >> 1) + bit;
        } else
            r >>= 1;
        bit >>= 2;
    }
    return r;
}

/* (x/span)^(exp16/16) in fixed point: repeated square roots give the
 * fractional powers 1/2, 1/4, 1/8, 1/16, the integer part multiplies by
 * x/span directly. Exact at both ends, monotonic in between. */
static uint32_t a20_pow_shape(uint32_t x, uint32_t span, uint8_t exp16) {
    if (x == 0u || span == 0u)
        return 0u;
    if (x >= span)
        return span;
    if (exp16 == A20_EXPONENT_LINEAR)
        return x; /* the default: no 64-bit divide, no roots, per pass */
    uint32_t q = (uint32_t)(((uint64_t)x << 16) / span); /* Q16 fraction */
    uint64_t acc = 65536u;
    for (unsigned i = 0; i < (unsigned)(exp16 >> 4); ++i)
        acc = acc * q >> 16;
    /* Only the roots the fractional bits actually use: exponent 1.50
     * needs one square root, not the whole chain. */
    uint32_t root = q;
    for (unsigned i = 0; i < 4; ++i) {
        if (!(exp16 & (0xFu >> i)))
            break;
        root = a20_isqrt(root << 16);
        if (exp16 & (8u >> i))
            acc = acc * root >> 16;
    }
    uint32_t out = (uint32_t)(acc * span >> 16);
    return out > span ? span : out;
}

/* A non-linear exponent replaces the curve preset; at exponent 1.00 the
 * preset applies unchanged, so records from before schema v2 shape the
 * same way they always did. */
static uint32_t a20_shape(uint32_t x, uint32_t span, uint8_t curve, uint8_t exp16) {
    if (exp16 != A20_EXPONENT_LINEAR)
        return a20_pow_shape(x, span, exp16);
    if (curve == 1)
        return x * x / span;
    if (curve == 2)
        return span - (span - x) * (span - x) / span;
    return x;
}

/* One stick, radial: deadzone and outer zone act on the distance from the
 * centre, so diagonals are not pulled toward the axes and the output reaches
 * full deflection in every direction. span is the usable raw travel
 * (XBOX_STICK_SPAN); the result keeps the centred 12-bit convention. */
static void a20_stick(uint16_t *x, uint16_t *y, uint32_t span, uint8_t dead_pct, uint8_t curve,
                      uint8_t outer_pct, uint8_t anti_pct, uint8_t square, uint8_t exp16) {
    if (square) {
        /* Per-axis mode keeps the previous behaviour for players who want it. */
        uint16_t *axes[2] = {x, y};
        for (unsigned a = 0; a < 2; ++a) {
            int32_t d = (int32_t)*axes[a] - 2048;
            uint32_t m = (uint32_t)(d < 0 ? -d : d), dead = span * dead_pct / 100u;
            uint32_t top = span - span * outer_pct / 100u;
            if (m <= dead) {
                *axes[a] = 2048u;
                continue;
            }
            if (top <= dead)
                top = dead + 1u;
            uint32_t t = m >= top ? span : (m - dead) * span / (top - dead);
            t = a20_shape(t, span, curve, exp16);
            uint32_t anti = span * anti_pct / 100u;
            t = anti + t * (span - anti) / span;
            *axes[a] = (uint16_t)(d < 0 ? 2048 - (int32_t)t : 2048 + (int32_t)t);
        }
        return;
    }
    int32_t dx = (int32_t)*x - 2048, dy = (int32_t)*y - 2048;
    uint32_t dead = span * dead_pct / 100u, top = span - span * outer_pct / 100u;
    uint32_t sq = (uint32_t)(dx * dx + dy * dy);
    /* isqrt(sq) <= dead exactly when sq < (dead + 1)^2, so a resting
     * stick never pays for the square root. */
    if (sq < (dead + 1u) * (dead + 1u)) {
        *x = *y = 2048u;
        return;
    }
    uint32_t m = a20_isqrt(sq);
    if (top <= dead)
        top = dead + 1u;
    uint32_t t = m >= top ? span : (m - dead) * span / (top - dead);
    t = a20_shape(t, span, curve, exp16);
    uint32_t anti = span * anti_pct / 100u;
    t = anti + t * (span - anti) / span;
    int32_t ox = 2048 + (int32_t)((int64_t)dx * (int32_t)t / (int32_t)m);
    int32_t oy = 2048 + (int32_t)((int64_t)dy * (int32_t)t / (int32_t)m);
    *x = (uint16_t)(ox < 0 ? 0 : ox > 4095 ? 4095 : ox);
    *y = (uint16_t)(oy < 0 ? 0 : oy > 4095 ? 4095 : oy);
}

static uint16_t a20_flip(uint16_t v) {
    int32_t r = 4096 - (int32_t)v;
    return (uint16_t)(r > 4095 ? 4095 : r);
}

/* Swap and invert first (they describe the hardware), then shape each stick
 * with its own deadzone and curve. */
static void a20_sticks(pro_input_t *in, uint32_t span) {
    const uint8_t *t = g_a20_tuning;
    uint8_t f = t[A20_K_STICK_FLAGS];
    if (f & 16u) {
        uint16_t a = in->lx, b = in->ly;
        in->lx = in->rx;
        in->ly = in->ry;
        in->rx = a;
        in->ry = b;
    }
    if (f & 1u)
        in->lx = a20_flip(in->lx);
    if (f & 2u)
        in->ly = a20_flip(in->ly);
    if (f & 4u)
        in->rx = a20_flip(in->rx);
    if (f & 8u)
        in->ry = a20_flip(in->ry);
    a20_stick(&in->lx, &in->ly, span, t[A20_K_DEADZONE], t[A20_K_CURVE], t[A20_K_OUTER],
              t[A20_K_ANTI], t[A20_K_DZ_SHAPE], t[A20_K_L_EXPONENT]);
    a20_stick(&in->rx, &in->ry, span, t[A20_K_R_DEADZONE], t[A20_K_R_CURVE], t[A20_K_R_OUTER],
              t[A20_K_R_ANTI], t[A20_K_R_DZ_SHAPE], t[A20_K_R_EXPONENT]);
}

/* Digital LT/RT follow the analog press point the player chose, with a
 * release point two thirds of the way down so a resting finger cannot
 * chatter. value is the processed 0..1023 trigger. */
static uint8_t a20_trigger_digital_ex(uint16_t value, uint8_t pressed, uint8_t pct) {
    uint32_t on = (uint32_t)pct * 1023u / 100u;
    uint32_t off = on * 2u / 3u;
    if (on == 0u)
        on = 1u;
    return pressed ? (uint8_t)(value > off) : (uint8_t)(value >= on);
}

static uint8_t a20_trigger_digital(uint16_t value, uint8_t pressed) {
    return a20_trigger_digital_ex(value, pressed, g_a20_tuning[A20_K_TRIG_DIGITAL]);
}

/* Hair trigger: the analog output snaps to full at the digital press point
 * and back to zero at the release point, for games that only read the
 * trigger as a button. There is no physical stop; the travel past the
 * press point simply stops mattering. */
static uint16_t a20_hair_trigger(uint16_t value, uint8_t pct, uint8_t *latched) {
    *latched = a20_trigger_digital_ex(value, *latched, pct);
    return *latched ? 1023u : 0u;
}

/* Turbo: an enabled output button held down alternates pressed/released at
 * the chosen rate. Canonical bit positions match a20_remap's table. */
static void a20_turbo(pro_input_t *in, uint32_t now_us, uint8_t profile) {
    static const uint8_t bank[A20_BUTTONS] = {0, 0, 0, 0, 2, 0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 1, 1};
    static const uint8_t mask[A20_BUTTONS] = {8, 4,  2, 1, 64, 64, 8,  4, 2,
                                              1, 16, 2, 1, 8,  4,  32, 64};
    const uint8_t *t = g_a20_tuning + A20_K_TURBO;
    if (!(t[0] | t[1] | t[2])) {
        return;
    }
    uint32_t half = 500000u / g_a20_tuning[A20_K_TURBO_RATE];
    if ((now_us / half) & 1u) {
        uint8_t *banks[3] = {&in->btn_right, &in->btn_shared, &in->btn_left};
        for (unsigned i = 0; i < A20_BUTTONS; ++i) {
            if (!(t[i >> 3] & (1u << (i & 7u)))) {
                continue;
            }
            unsigned target = i;
            if (profile == PROFILE_SWITCH && i < 4u) {
                target = (i & 1u) ? i - 1u : i + 1u;
            }
            *banks[bank[target]] &= (uint8_t)~mask[target];
        }
    }
}

/* Deadzone (lo), software stop (hi: full output from there on) and the
 * curve exponent, per trigger. */
static uint16_t a20_trigger_ex(uint16_t value, uint8_t lo_pct, uint8_t hi_pct, uint8_t exp16) {
    uint32_t lo = (uint32_t)lo_pct * 1023u / 100u;
    uint32_t hi = (uint32_t)hi_pct * 1023u / 100u;
    if (value <= lo)
        return 0;
    if (value >= hi)
        return 1023;
    uint32_t t = ((uint32_t)value - lo) * 1023u / (hi - lo);
    return (uint16_t)a20_pow_shape(t, 1023u, exp16);
}

/* SOCD cleaning for the D-pad (btn_left bits: Down 1, Up 2, Right 4,
 * Left 8), applied to the remapped output so a remapped D-pad is cleaned
 * too. Last-input wins tracks press order per axis; up priority lets Up
 * win vertically and neutralises Left+Right. */
typedef struct {
    uint8_t prev;      /* D-pad bits last pass */
    uint8_t v_winner;  /* 0 none, 1 Down, 2 Up */
    uint8_t h_winner;  /* 0 none, 4 Right, 8 Left */
} a20_socd_t;

static uint8_t a20_socd_axis(uint8_t bits, uint8_t prev, uint8_t neg, uint8_t pos,
                             uint8_t *winner) {
    uint8_t held = bits & (uint8_t)(neg | pos);
    if (held != (uint8_t)(neg | pos)) {
        *winner = held;
        return held;
    }
    uint8_t fresh = held & (uint8_t)~prev;
    if (fresh == neg || fresh == pos)
        *winner = fresh;
    if (*winner != neg && *winner != pos)
        *winner = 0u;
    return *winner;
}

static void a20_socd(pro_input_t *in, a20_socd_t *state) {
    uint8_t mode = g_a20_tuning[A20_K_SOCD];
    uint8_t bits = in->btn_left & 0x0Fu;
    uint8_t out = bits;
    if (mode == 1u) {
        if ((bits & 3u) == 3u)
            out &= (uint8_t)~3u;
        if ((bits & 12u) == 12u)
            out &= (uint8_t)~12u;
        state->v_winner = state->h_winner = 0u;
    } else if (mode == 2u) {
        out = (uint8_t)(a20_socd_axis(bits, state->prev, 1u, 2u, &state->v_winner) |
                        a20_socd_axis(bits, state->prev, 8u, 4u, &state->h_winner));
    } else if (mode == 3u) {
        if ((bits & 3u) == 3u)
            out &= (uint8_t)~1u; /* Up wins over Down */
        if ((bits & 12u) == 12u)
            out &= (uint8_t)~12u;
        state->v_winner = state->h_winner = 0u;
    } else {
        state->v_winner = state->h_winner = 0u;
    }
    state->prev = bits;
    in->btn_left = (uint8_t)((in->btn_left & 0xF0u) | out);
}

/* Remap the canonical pre-profile bits, ORing repeated destinations. */
static void a20_remap(pro_input_t *in, uint8_t profile) {
    static const uint8_t bank[A20_BUTTONS] = {0, 0, 0, 0, 2, 0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 1, 1};
    static const uint8_t mask[A20_BUTTONS] = {8, 4,  2, 1, 64, 64, 8,  4, 2,
                                              1, 16, 2, 1, 8,  4,  32, 64};
    uint8_t input[3] = {in->btn_right, in->btn_shared, in->btn_left};
    uint8_t output[3] = {(uint8_t)(input[0] & 0x80u), 0u, (uint8_t)(input[2] & 0x80u)};
    /* Switch face buttons are already position-translated by the caller. */
    if (profile == PROFILE_SWITCH) {
        uint8_t f = input[0] & 15u;
        input[0] = (uint8_t)((input[0] & 0xf0u) | ((f & 1u) << 1) | ((f & 2u) >> 1) |
                             ((f & 4u) << 1) | ((f & 8u) >> 1));
    }
    for (unsigned i = 0; i < A20_BUTTONS; ++i)
        if (input[bank[i]] & mask[i]) {
            unsigned target = g_a20_tuning[8 + i];
            output[bank[target]] |= mask[target];
        }
    if (profile == PROFILE_SWITCH) {
        uint8_t f = output[0] & 15u;
        output[0] = (uint8_t)((output[0] & 0xf0u) | ((f & 1u) << 1) | ((f & 2u) >> 1) |
                              ((f & 4u) << 1) | ((f & 8u) >> 1));
    }
    in->btn_right = output[0];
    in->btn_shared = output[1];
    in->btn_left = output[2];
}

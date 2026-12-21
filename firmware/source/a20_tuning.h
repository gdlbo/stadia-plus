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
__attribute__((used, section(".rodata.buildstamp")))
const char stadia_build_stamp[] = STADIA_BUILD_STAMP_MARKER STADIA_BUILD_ID;

enum { A20_TUNING_SIZE = 25, A20_BUTTONS = 17 };
#define A20_DEFAULT_VALUES 4,0,0,0,100,100,3,10, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16
static uint8_t g_a20_tuning[A20_TUNING_SIZE] = {
    A20_DEFAULT_VALUES
};
/* Each profile owns a committed tuning record. The live legacy-sized array
 * remains the hot-path view for existing input processing. */
static uint8_t g_a20_profile_tuning[PROFILE_COUNT][A20_TUNING_SIZE] = {
    [0 ... PROFILE_COUNT-1] = { A20_DEFAULT_VALUES }
};
static uint8_t g_a20_committed_profiles[PROFILE_COUNT][A20_TUNING_SIZE] = {
    [0 ... PROFILE_COUNT-1] = { A20_DEFAULT_VALUES }
};
static uint8_t g_a20_profile_records_valid;

static void a20_profile_select(uint8_t profile) {
    if (profile >= PROFILE_COUNT) return;
    for (unsigned i=0;i<A20_TUNING_SIZE;++i) {
        g_a20_tuning[i]=g_a20_profile_tuning[profile][i];
    }
}

static void a20_profile_store_live(uint8_t profile) {
    if (profile >= PROFILE_COUNT) return;
    for (unsigned i=0;i<A20_TUNING_SIZE;++i) {
        g_a20_profile_tuning[profile][i]=g_a20_tuning[i];
    }
}
typedef struct {
    uint8_t tuning[A20_TUNING_SIZE];
    uint16_t centers[4]; /* RX, RY, LX, LY, matching ADC order */
    uint8_t centers_valid;
} a20_snapshot_t;
static a20_snapshot_t g_a20_committed = { .tuning = { A20_DEFAULT_VALUES } };

static void a20_snapshot_live(a20_snapshot_t *dst, const uint16_t centers[4],
                              uint8_t centers_valid) {
    for (unsigned i=0;i<A20_TUNING_SIZE;++i) dst->tuning[i]=g_a20_tuning[i];
    dst->centers_valid=centers_valid ? 1u : 0u;
    for (unsigned i=0;i<4;++i) dst->centers[i]=centers_valid ? centers[i] : 0u;
}

typedef struct {
    uint32_t magic;
    uint16_t centers[4];
    uint8_t valid, reserved[3];
    uint32_t crc;
} a20_centers_record_t;

static int a20_centers_valid(const a20_centers_record_t *r, uint32_t crc) {
    if (r->magic!=0x314c4143u || r->crc!=crc || r->valid>1u) return 0;
    for (unsigned i=0;i<4;++i) if (r->centers[i]>4095u) return 0;
    return 1;
}

static void a20_restore_centers(uint16_t idle[6], uint16_t centers[4], uint8_t valid) {
    for (unsigned i=0;i<4;++i) {
        if (valid) idle[i]=centers[i];
        else centers[i]=idle[i];
    }
}

static void a20_capture_baseline(uint16_t baseline[4], const uint16_t idle[6]) {
    for (unsigned i=0;i<4;++i) baseline[i]=idle[i];
}

static void a20_reset_centers(uint16_t idle[6], uint16_t centers[4],
                              const uint16_t baseline[4]) {
    for (unsigned i=0;i<4;++i) idle[i]=centers[i]=baseline[i];
}
static void a20_reset(void) {
    static const uint8_t defaults[A20_TUNING_SIZE]={A20_DEFAULT_VALUES};
    for (unsigned i=0;i<A20_TUNING_SIZE;++i) g_a20_tuning[i]=defaults[i];
}

static void a20_reset_profiles(void) {
    static const uint8_t defaults[A20_TUNING_SIZE]={A20_DEFAULT_VALUES};
    for (unsigned profile=0;profile<PROFILE_COUNT;++profile) {
        for (unsigned i=0;i<A20_TUNING_SIZE;++i) {
            g_a20_profile_tuning[profile][i]=defaults[i];
            g_a20_committed_profiles[profile][i]=defaults[i];
        }
    }
    g_a20_profile_records_valid=0u;
}

static int a20_valid(const uint8_t *v) {
    if (v[0]>4 || v[1]>40 || v[2]>2 || v[3]>99 || v[4]<1 || v[4]>100 ||
        v[3]>=v[4] || v[5]>100 || v[6]>60 || v[7]>60) return 0;
    for (unsigned i=8; i<A20_TUNING_SIZE; ++i) if (v[i]>=A20_BUTTONS) return 0;
    return 1;
}

static int a20_set(uint8_t key, uint8_t value) {
    if (key>=A20_TUNING_SIZE) return 0;
    uint8_t old=g_a20_tuning[key];
    g_a20_tuning[key]=value;
    if (!a20_valid(g_a20_tuning)) { g_a20_tuning[key]=old; return 0; }
    return 1;
}

/* The extension follows the old record unchanged; absent or damaged data must
 * leave defaults intact without preventing restoration of the old record. */
static int a20_load(uint32_t magic, const uint8_t *data, uint32_t stored_crc,
                    uint32_t calculated_crc) {
    if (magic!=0x30325441u || stored_crc!=calculated_crc || !a20_valid(data)) return 0;
    for (unsigned i=0;i<A20_TUNING_SIZE;++i) g_a20_tuning[i]=data[i];
    return 1;
}

/* Per-axis deadzone and fixed-point curves, preserving full-scale endpoints. */
static uint16_t a20_axis(uint16_t raw) {
    int32_t d=(int32_t)raw-2048;
    uint32_t span=d<0?2048u:2047u, magnitude=(uint32_t)(d<0?-d:d);
    uint32_t dead=span*g_a20_tuning[1]/100u;
    if (magnitude<=dead) return 2048u;
    uint32_t x=(magnitude-dead)*span/(span-dead);
    if (g_a20_tuning[2]==1) x=x*x/span;
    else if (g_a20_tuning[2]==2) x=span-(span-x)*(span-x)/span;
    return (uint16_t)(d<0?2048-(int32_t)x:2048+(int32_t)x);
}

static uint16_t a20_trigger(uint16_t value) {
    uint32_t lo=(uint32_t)g_a20_tuning[3]*1023u/100u;
    uint32_t hi=(uint32_t)g_a20_tuning[4]*1023u/100u;
    if (value<=lo) return 0;
    if (value>=hi) return 1023;
    return (uint16_t)(((uint32_t)value-lo)*1023u/(hi-lo));
}

/* Remap the canonical pre-profile bits, ORing repeated destinations. */
static void a20_remap(pro_input_t *in, uint8_t profile) {
    static const uint8_t bank[A20_BUTTONS]={0,0,0,0,2,0,1,1,1,1,1,2,2,2,2,1,1};
    static const uint8_t mask[A20_BUTTONS]={8,4,2,1,64,64,8,4,2,1,16,2,1,8,4,32,64};
    uint8_t input[3]={in->btn_right,in->btn_shared,in->btn_left};
    uint8_t output[3]={ (uint8_t)(input[0]&0x80u), 0u, (uint8_t)(input[2]&0x80u) };
    /* Switch face buttons are already position-translated by the caller. */
    if (profile==PROFILE_SWITCH) {
        uint8_t f=input[0]&15u;
        input[0]=(uint8_t)((input[0]&0xf0u)|((f&1u)<<1)|((f&2u)>>1)|((f&4u)<<1)|((f&8u)>>1));
    }
    for (unsigned i=0;i<A20_BUTTONS;++i) if (input[bank[i]]&mask[i]) {
        unsigned target=g_a20_tuning[8+i];
        output[bank[target]]|=mask[target];
    }
    if (profile==PROFILE_SWITCH) {
        uint8_t f=output[0]&15u;
        output[0]=(uint8_t)((output[0]&0xf0u)|((f&1u)<<1)|((f&2u)>>1)|((f&4u)<<1)|((f&8u)>>1));
    }
    in->btn_right=output[0]; in->btn_shared=output[1]; in->btn_left=output[2];
}

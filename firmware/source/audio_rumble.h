#pragma once
#include <stdint.h>

/* Audio-to-rumble: the headphone channels of the USB audio stream are
 * tapped (never modified), low-passed per channel and folded into an
 * envelope for the two ERM motors. It only runs while the host sends no
 * rumble of its own, and never in the DualSense profile, where channels
 * 3-4 already carry authored PCM haptics. The envelope is capped well
 * below full motor power; the existing rumble watchdog still bounds a
 * stream that stops mid-effect. */

enum {
    /* The envelope rides the PCM-haptics source, which rumble_apply()
     * folds through the voice-coil sqrt curve: 49 here lands at 70% motor
     * target, not 83%. The ERM onset kick can still overshoot briefly. */
    AUDIO_RUMBLE_MAX_PCT = 49,
    AUDIO_RUMBLE_GATE_PCT = 4
};

typedef struct {
    int32_t low[2];       /* one-pole low-pass state per channel */
    uint32_t peak[2];     /* window peak of the filtered signal, percent */
    uint32_t sumsq[2];    /* window sum of squares, percent^2 */
    uint32_t count;       /* frames in the window */
    uint8_t env[2];       /* decaying envelope state, percent */
} audio_rumble_t;

static void audio_rumble_reset(audio_rumble_t *a) {
    for (unsigned i = 0u; i < 2u; ++i) {
        a->low[i] = 0;
        a->peak[i] = 0u;
        a->sumsq[i] = 0u;
        a->env[i] = 0u;
    }
    a->count = 0u;
}

/* One stereo frame of the headphone mix. The shift sets the corner near
 * 120 Hz at 48 kHz, so bass and impacts drive the motors and voices do
 * not. Read-only tap: the samples themselves are untouched. */
static void audio_rumble_feed(audio_rumble_t *a, int16_t left, int16_t right) {
    if (a->count >= 16384u) {
        /* Window not closed for a third of a second (stalled loop):
         * halve the accumulators so sumsq can never overflow, however
         * long the stream runs between windows. */
        a->count /= 2u;
        a->sumsq[0] /= 2u;
        a->sumsq[1] /= 2u;
    }
    int32_t in[2] = {left, right};
    for (unsigned i = 0u; i < 2u; ++i) {
        a->low[i] += (in[i] - a->low[i]) >> 6;
        int32_t v = a->low[i];
        uint32_t pct = (uint32_t)(v < 0 ? -v : v) * 100u / 32768u;
        if (pct > a->peak[i])
            a->peak[i] = pct;
        a->sumsq[i] += pct * pct;
    }
    a->count++;
}

static uint32_t audio_rumble_isqrt(uint32_t v) {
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

/* Close the window (called on the same ~8 ms cadence as the DualSense
 * PCM haptics envelope) and return the motor percentages. Peak and RMS
 * are blended like the haptics path, idle noise is gated, and the state
 * decays between windows so gaps in the stream do not chop the motor. */
static void audio_rumble_window(audio_rumble_t *a, uint8_t out[2]) {
    for (unsigned i = 0u; i < 2u; ++i) {
        uint32_t rms = a->count ? audio_rumble_isqrt(a->sumsq[i] / a->count) : 0u;
        uint32_t env = (a->peak[i] + rms * 141u / 100u) / 2u;
        if (env < AUDIO_RUMBLE_GATE_PCT)
            env = 0u;
        uint32_t decayed = (uint32_t)a->env[i] * 60u / 100u;
        if (decayed > env)
            env = decayed;
        if (env > AUDIO_RUMBLE_MAX_PCT)
            env = AUDIO_RUMBLE_MAX_PCT;
        a->env[i] = (uint8_t)env;
        out[i] = (uint8_t)env;
        a->peak[i] = 0u;
        a->sumsq[i] = 0u;
    }
    a->count = 0u;
}

/* Host rumble and DualSense PCM haptics always win: audio-to-rumble is
 * only for games that send audio but no vibration. */
static int audio_rumble_allowed(int enabled, int dualsense_profile, uint8_t classic_left,
                                uint8_t classic_right, int haptics_active) {
    return enabled && !dualsense_profile && !classic_left && !classic_right && !haptics_active;
}

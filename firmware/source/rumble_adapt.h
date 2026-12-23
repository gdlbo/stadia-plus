#pragma once
#include <stdint.h>

/* Smart translation of host rumble models onto Stadia's two ERM motors
 * (heavy left, light right -- the classic strong/weak pairing), kept pure
 * for host tests.
 *
 * The models arriving here differ in kind, not just in scale:
 *  - Xbox/Stadia classic magnitudes are ERM motor voltages already, so
 *    they pass through linearly (only trigger folding and the envelope
 *    below touch them);
 *  - DualSense classic bytes are voice-coil amplitudes: perceived force
 *    tracks amplitude, while ERM force grows with duty squared, hence
 *    the square-root curve for that profile;
 *  - Switch HD-rumble amplitude codes are logarithmic, so the decoded
 *    percentage is already perceptual and must NOT get the sqrt curve
 *    on top (see switch_rumble.h for the band demix);
 *  - DualSense audio-haptics PCM is a waveform: only its envelope can
 *    drive an ERM, extracted in a2dp_output.h.
 *
 * ERM inertia is the other half: spin-up/down takes tens of ms, so a
 * short or quiet authored pulse can end before the motor moves, and a
 * step change arrives late and smeared. The envelope compensates with
 * a brief overdrive kick on onset/attack (the software version of what
 * haptic driver ICs do with back-EMF overdrive) and stretches isolated
 * sub-40 ms pulses to a minimum on-time, preserving their energy
 * instead of losing them. Release is not stretched: the motor coasts
 * down on its own, and authored stops stay stops. */

static uint32_t rumble_isqrt32(uint32_t v) {
    uint32_t r = 0u;
    uint32_t bit = 1u << 30;
    while (bit > v)
        bit >>= 2;
    while (bit) {
        if (v >= r + bit) {
            v -= r + bit;
            r = (r >> 1) + bit;
        } else {
            r >>= 1;
        }
        bit >>= 2;
    }
    return r;
}

/* Energy (RMS) mix of two bands/actuators driving one motor: combined
 * effects add in power, not amplitude, so 50+50 reads ~71, not 100
 * (sum, clipped) and not 50 (max, losing the second band entirely).
 * weight_b_pct discounts the second source (e.g. the Switch high band
 * on an ERM, whose speed -- and therefore force -- is already spent
 * reaching that band). */
static uint8_t rumble_mix_energy(uint8_t a, uint8_t b, uint8_t weight_b_pct) {
    uint32_t bw = ((uint32_t)b * weight_b_pct + 50u) / 100u;
    uint32_t v = rumble_isqrt32((uint32_t)a * a + bw * bw);
    if (v == 0u && (a != 0u || b != 0u))
        v = 1u; /* a quiet authored band must not round away */
    return (uint8_t)(v > 100u ? 100u : v);
}

/* Soft-OR fold of a secondary actuator into a grip motor (Xbox impulse
 * triggers, DualSense PCM under classic rumble): the secondary alone
 * keeps its authored strength, combined it still adds audibly, and the
 * result saturates smoothly instead of clipping at the max. */
static uint8_t rumble_soft_or(uint8_t main_pct, uint8_t extra_pct) {
    uint32_t v = main_pct + (uint32_t)extra_pct * (100u - main_pct) / 100u;
    return (uint8_t)(v > 100u ? 100u : v);
}

/* Voice-coil amplitude -> ERM duty percentage: force ~ duty^2, so
 * duty ~ sqrt(amplitude). 10% -> 32, 25% -> 50, 50% -> 71. Without it
 * quiet DualSense effects fall into the ERM dead zone and mids feel
 * half of what was authored. */
static uint8_t rumble_curve_vca(uint8_t pct) {
    if (pct > 100u)
        pct = 100u;
    return (uint8_t)rumble_isqrt32((uint32_t)pct * 100u);
}

/* Per-motor envelope state. Times are microseconds, wrap-safe. */
typedef struct {
    uint8_t target;      /* authored level after curve/mixing, 0..100 */
    uint8_t output;      /* level currently driven (kick/stretch aware) */
    uint32_t onset_at;   /* when the motor last left rest */
    uint32_t kick_until; /* overdrive deadline, 0 = no kick running */
    uint8_t from_rest;   /* current pulse started from rest (stretchable) */
} rumble_env_t;

#define RUMBLE_MIN_PULSE_US 40000u

/* Feed a new authored target; returns the level to drive now. */
static uint8_t rumble_env_set(rumble_env_t *e, uint8_t target, uint32_t now_us) {
    if (target > 100u)
        target = 100u;
    if (target == e->target && (target != 0u || e->output == 0u))
        return e->output; /* refresh of the same effect: no re-kick */
    uint8_t prev = e->target;
    e->target = target;
    if (target == 0u) {
        /* Stretch an isolated short pulse to the minimum on-time; a
         * stop after a sustained effect applies immediately. */
        if (e->from_rest && e->output != 0u &&
            (uint32_t)(now_us - e->onset_at) < RUMBLE_MIN_PULSE_US) {
            e->kick_until = e->onset_at + RUMBLE_MIN_PULSE_US;
            return e->output;
        }
        e->output = 0u;
        e->kick_until = 0u;
        e->from_rest = 0u;
        return 0u;
    }
    if (prev == 0u && e->output == 0u) {
        /* Onset from rest: overdrive past stiction, longer and harder
         * for quiet targets, which otherwise may never start turning. */
        uint32_t kick = (uint32_t)target + 45u;
        if (kick < 55u)
            kick = 55u;
        if (kick > 100u)
            kick = 100u;
        e->output = (uint8_t)kick;
        e->onset_at = now_us;
        e->from_rest = 1u;
        e->kick_until = now_us + 18000u + (100u - target) * 200u;
        return e->output;
    }
    e->from_rest = 0u;
    if (target >= prev + 35u) {
        /* Sharp attack while already spinning: brief overshoot so the
         * speed change lands when authored, not ~50 ms later. */
        uint32_t kick = (uint32_t)target + 30u;
        e->output = (uint8_t)(kick > 100u ? 100u : kick);
        e->kick_until = now_us + 15000u;
        return e->output;
    }
    e->output = target;
    e->kick_until = 0u;
    return e->output;
}

/* Advance time; returns the level to drive, or 0xFF when unchanged. */
static uint8_t rumble_env_poll(rumble_env_t *e, uint32_t now_us) {
    if (!e->kick_until || (int32_t)(now_us - e->kick_until) < 0)
        return 0xFFu;
    e->kick_until = 0u;
    if (e->output == e->target)
        return 0xFFu;
    e->output = e->target;
    if (e->target == 0u)
        e->from_rest = 0u;
    return e->output;
}

static void rumble_env_reset(rumble_env_t *e) {
    e->target = 0u;
    e->output = 0u;
    e->onset_at = 0u;
    e->kick_until = 0u;
    e->from_rest = 0u;
}

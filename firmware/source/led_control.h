#pragma once
#include <stdint.h>

/* RAM-only preference. Apply to logical status PWM, never to motor PWM. */
enum { LED_LEVEL_COUNT = 5u };
static const uint8_t k_led_pwm[LED_LEVEL_COUNT] = {0u, 26u, 64u, 128u, 255u};
static const uint8_t k_led_percent[LED_LEVEL_COUNT] = {0u, 10u, 25u, 50u, 100u};
static uint8_t g_led_level = LED_LEVEL_COUNT - 1u;

static uint8_t led_scale(uint8_t value) {
    uint32_t scale = g_led_level < LED_LEVEL_COUNT ? k_led_pwm[g_led_level] : 0u;
    return (uint8_t)(((uint32_t)value * scale + 127u) / 255u);
}

static uint8_t led_adjust(uint8_t level, int direction) {
    if (level >= LED_LEVEL_COUNT)
        level = 0u;
    if (direction > 0 && level + 1u < LED_LEVEL_COUNT)
        ++level;
    if (direction < 0 && level > 0u)
        --level;
    return level;
}

typedef struct {
    uint8_t guide_latched;
    uint8_t direction_latched;
    uint8_t masked_directions;
} led_chord_t;

/* One step per D-pad press. Keep Stadia held and tap Up/Down for more steps.
 * Mask consumed directions until released, even if Guide is released first. */
static int led_chord_step(led_chord_t *state, int guide, int up, int down, int blocked) {
    if (!guide)
        state->guide_latched = 0u;
    uint8_t pressed = (up ? 2u : 0u) | (down ? 1u : 0u);
    state->masked_directions &= pressed;
    if (!pressed)
        state->direction_latched = 0u;
    if (!guide || !pressed || blocked)
        return 0;
    state->guide_latched = 1u;
    state->masked_directions |= pressed;
    if (state->direction_latched)
        return 0;
    state->direction_latched = 1u;
    if (up && !down)
        return 1;
    if (down && !up)
        return -1;
    return 0;
}

/* Status LED patterns (tuning key 47). Pattern 0 is the ordinary status
 * light; the others replace it while no higher-priority indication
 * (calibration, player slot, charging, battery alert, profile show) owns
 * the LED. Values are logical orange/white levels before the manual
 * brightness scale. */
enum {
    LED_PATTERN_STATUS = 0,
    LED_PATTERN_SOLID_WHITE = 1,
    LED_PATTERN_SOLID_ORANGE = 2,
    LED_PATTERN_BREATHE_WHITE = 3,
    LED_PATTERN_BREATHE_ORANGE = 4,
    LED_PATTERN_BLINK_WHITE = 5,
    LED_PATTERN_OFF = 6
};

/* Triangle wave 0..255..0 over period_us, quantised to steps of 8 so the
 * LED driver is not rewritten on every main-loop pass. */
static uint8_t led_triangle(uint32_t now, uint32_t period_us) {
    uint32_t phase = now % period_us;
    uint32_t half = period_us / 2u;
    uint32_t v = phase < half ? phase * 255u / half : (period_us - phase) * 255u / half;
    return (uint8_t)(v & ~7u);
}

static int led_pattern(uint8_t pattern, uint32_t now, uint8_t *orange, uint8_t *white) {
    *orange = *white = 0u;
    switch (pattern) {
    case LED_PATTERN_SOLID_WHITE:
        *white = 255u;
        return 1;
    case LED_PATTERN_SOLID_ORANGE:
        *orange = 255u;
        return 1;
    case LED_PATTERN_BREATHE_WHITE:
        *white = led_triangle(now, 4000000u);
        return 1;
    case LED_PATTERN_BREATHE_ORANGE:
        *orange = led_triangle(now, 4000000u);
        return 1;
    case LED_PATTERN_BLINK_WHITE:
        *white = ((now / 500000u) & 1u) ? 0u : 255u;
        return 1;
    case LED_PATTERN_OFF:
        return 1;
    default:
        return 0;
    }
}

/* Charging indication from the BQ25601 status register (REG08: CHG_STAT
 * in bits 4:3, PG_STAT/VBUS in bit 2) and the fuel-gauge percent. While
 * charging, the manual brightness does not apply: the orange light pulses
 * with a peak that grows with the charge, a full battery on VBUS is a
 * steady white, and a low battery off the charger blinks orange. soc is
 * 0..100, or above 100 when unknown; reg08 0xFF means unread. Returns 1
 * while the indication owns the LED; levels are final PWM values. */
#define LED_CHARGE_LOW_PERCENT 15u
static int led_charge_indication(uint8_t reg08, uint16_t soc, uint32_t now, int low_blink,
                                 uint8_t *orange, uint8_t *white) {
    *orange = *white = 0u;
    if (reg08 == 0xFFu)
        return 0;
    uint8_t chg_stat = (uint8_t)((reg08 >> 3) & 3u);
    int vbus = (reg08 & 4u) != 0u;
    if (vbus && (chg_stat == 3u || soc >= 100u)) {
        *white = 180u; /* full: steady */
        return 1;
    }
    if (chg_stat == 1u || chg_stat == 2u) {
        uint32_t peak = soc <= 100u ? 64u + 191u * soc / 100u : 160u;
        uint32_t pulse = led_triangle(now, 2000000u);
        *orange = (uint8_t)(16u + (peak - 16u) * pulse / 255u);
        return 1;
    }
    if (vbus && soc <= 100u) {
        /* On VBUS but not charging (charge held off): steady level by
         * charge so plugging in still reads as a charge state. */
        *orange = (uint8_t)(32u + 160u * soc / 100u);
        return 1;
    }
    if (low_blink && !vbus && soc <= LED_CHARGE_LOW_PERCENT) {
        *orange = ((now / 500000u) & 1u) ? 0u : 255u;
        return 1;
    }
    return 0;
}

/* Blink phase from a deadline instead of dividing the clock every pass.
 * Resyncs from the absolute phase when the half-period changes or the
 * caller was away for more than one half-period (sleep, profile switch). */
typedef struct {
    uint32_t deadline;
    uint32_t half_us;
    uint8_t phase;
    uint8_t primed;
} led_phase_t;

static uint8_t led_phase(led_phase_t *s, uint32_t now, uint32_t half_us) {
    if (!s->primed || s->half_us != half_us ||
        (int32_t)(now - s->deadline) > (int32_t)half_us) {
        s->half_us = half_us;
        s->phase = (uint8_t)((now / half_us) & 1u);
        s->deadline = now - (now % half_us) + half_us;
        s->primed = 1u;
        return s->phase;
    }
    if ((int32_t)(now - s->deadline) >= 0) {
        s->phase ^= 1u;
        s->deadline += half_us;
    }
    return s->phase;
}

/* Two-sample button debounce: a bank changes state only after the same
 * raw value on two consecutive main-loop passes (~83 us apart), which
 * drops single-pass contact bounce for one pass of added latency. */
typedef struct {
    uint32_t stable;
    uint32_t candidate;
} button_debounce_t;

static uint32_t button_debounce(button_debounce_t *s, uint32_t raw) {
    uint32_t changed = raw ^ s->stable;
    s->stable ^= changed & s->candidate;
    s->candidate = raw ^ s->stable;
    return s->stable;
}

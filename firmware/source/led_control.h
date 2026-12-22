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

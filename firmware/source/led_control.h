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

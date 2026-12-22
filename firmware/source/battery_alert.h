#pragma once
#include <stdint.h>

/* Low-battery warning (option STADIA_OPT_BATTERY_ALERT).
 *
 * Level 1 at 15 % and level 2 at 5 % of charge while running on battery.
 * Entering a level plays a short haptic pattern once (two or three pulses);
 * while a level is active the LED shows the same number of amber flashes
 * every eight seconds. Charging, or charge back above 20 %, clears it. */
#define BATTERY_ALERT_LOW 15u
#define BATTERY_ALERT_CRITICAL 5u
#define BATTERY_ALERT_CLEAR 20u
#define BATTERY_ALERT_PULSE_US 120000u
#define BATTERY_ALERT_GAP_US 150000u
#define BATTERY_ALERT_LED_PERIOD_US 8000000u

typedef struct {
    uint8_t level;       /* 0 none, 1 low, 2 critical */
    uint8_t haptic;      /* pattern pending/running */
    uint32_t started_at; /* pattern start */
} battery_alert_t;

/* soc is 0..100 or >100 when unknown. Returns 1 when a new pattern starts. */
static int battery_alert_update(battery_alert_t *a, uint16_t soc, int on_battery, uint32_t now) {
    if (!on_battery || (soc <= 100u && soc >= BATTERY_ALERT_CLEAR)) {
        a->level = 0u;
        a->haptic = 0u;
        return 0;
    }
    if (soc > 100u)
        return 0;
    uint8_t want = soc <= BATTERY_ALERT_CRITICAL ? 2u : soc <= BATTERY_ALERT_LOW ? 1u : a->level;
    if (want > a->level) {
        a->level = want;
        a->haptic = 1u;
        a->started_at = now;
        return 1;
    }
    return 0;
}

/* Motor on/off for the running pattern; clears haptic when it is over. */
static int battery_alert_motor(battery_alert_t *a, uint32_t now, int *done) {
    *done = 0;
    if (!a->haptic)
        return 0;
    uint32_t slot = BATTERY_ALERT_PULSE_US + BATTERY_ALERT_GAP_US;
    uint32_t t = now - a->started_at;
    uint32_t pulses = a->level + 1u;
    if (t >= pulses * slot) {
        a->haptic = 0u;
        *done = 1;
        return 0;
    }
    return (t % slot) < BATTERY_ALERT_PULSE_US;
}

/* Amber flash state for the LED overlay; returns 1 while it owns the LED. */
static int battery_alert_led(const battery_alert_t *a, uint32_t now, uint8_t *amber) {
    if (!a->level)
        return 0;
    uint32_t t = now % BATTERY_ALERT_LED_PERIOD_US;
    uint32_t pulses = a->level + 1u, slot = 300000u;
    if (t >= pulses * slot)
        return 0;
    *amber = (t % slot) < 150000u ? 255u : 0u;
    return 1;
}

#pragma once
#include <stdint.h>

/* Start-to-reconnect gesture.
 *
 * A reconnect is a NEW Start press while eligible, not a held Start carried
 * over from gameplay/selection.  `pressed` is the raw Start bit, `eligible`
 * means a known peer exists and the radio is idle, and `blocked` suppresses
 * the gesture while another UI chord is active.
 *
 * The production caller also passes `g_wired_input` in `blocked`: while a USB
 * host is actively taking input, Start must stay a normal gamepad button and
 * must never be consumed by the reconnect path (Start-button fix).
 *
 * The initiating press is consumed through a stable release even if the link
 * becomes ready before the user lets go. */
typedef struct {
    uint32_t changed_at;
    uint8_t raw, down, candidate, consume;
} start_reconnect_t;
static int start_reconnect_step(start_reconnect_t *s, uint32_t now, int pressed, int eligible,
                                int blocked) {
    uint8_t raw = pressed ? 1u : 0u;
    if (raw != s->raw) {
        s->raw = raw;
        s->changed_at = now;
        if (raw) {
            s->candidate = eligible && !blocked;
            if (s->candidate)
                s->consume = 1u;
        }
    }
    if (!eligible || blocked)
        s->candidate = 0u;
    if ((uint32_t)(now - s->changed_at) < 20000u)
        return 0;
    if (!raw) {
        s->down = s->candidate = s->consume = 0;
        return 0;
    }
    if (s->down)
        return 0;
    s->down = 1u;
    if (s->candidate) {
        s->candidate = 0u;
        return 1;
    }
    return 0;
}

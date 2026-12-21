#pragma once
#include <stdint.h>

/* Wireless input-report pacing on the microsecond GPT clock.
 *
 * A report goes out as soon as the input changes, but never closer than
 * min_us to the previous one, and at least every keepalive_us while nothing
 * changes. The old cadence counted main-loop iterations (every 128/256
 * passes, ~11/21 ms), so it drifted with USB, audio and radio load and added
 * up to a full period of latency to every button press. */
typedef struct {
    uint32_t sent_at;
    uint8_t last[16];
    uint8_t primed;
} report_pacer_t;

static int report_pacer_due(const report_pacer_t *p, uint32_t now,
                            const uint8_t *state, unsigned n,
                            uint32_t min_us, uint32_t keepalive_us) {
    if (!p->primed) return 1;
    uint32_t since = now - p->sent_at;
    if (since >= keepalive_us) return 1;
    if (since < min_us) return 0;
    for (unsigned i = 0u; i < n && i < sizeof(p->last); ++i)
        if (p->last[i] != state[i]) return 1;
    return 0;
}

static void report_pacer_sent(report_pacer_t *p, uint32_t now,
                              const uint8_t *state, unsigned n) {
    p->sent_at = now;
    p->primed = 1u;
    for (unsigned i = 0u; i < n && i < sizeof(p->last); ++i) p->last[i] = state[i];
}

static void report_pacer_reset(report_pacer_t *p) { p->primed = 0u; }

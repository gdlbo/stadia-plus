#pragma once
#include <stdint.h>
#include "controller_profile.h"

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

static int report_pacer_due(const report_pacer_t *p, uint32_t now, const uint8_t *state, unsigned n,
                            uint32_t min_us, uint32_t keepalive_us) {
    if (!p->primed)
        return 1;
    uint32_t since = now - p->sent_at;
    if (since >= keepalive_us)
        return 1;
    if (since < min_us)
        return 0;
    for (unsigned i = 0u; i < n && i < sizeof(p->last); ++i)
        if (p->last[i] != state[i])
            return 1;
    return 0;
}

static void report_pacer_sent(report_pacer_t *p, uint32_t now, const uint8_t *state, unsigned n) {
    p->sent_at = now;
    p->primed = 1u;
    for (unsigned i = 0u; i < n && i < sizeof(p->last); ++i)
        p->last[i] = state[i];
}

static void report_pacer_reset(report_pacer_t *p) {
    p->primed = 0u;
}

/* Input fingerprint for wireless change detection: buttons plus axes and
 * triggers. Axes are 12-bit and enter at >>2 (10 bits, two bytes each):
 * the old >>4 (8-bit) signature swallowed up to 15 counts of stick travel,
 * so slow precise movement produced no report until it crossed a 16-count
 * boundary and then jumped. 4-count steps stay above ADC noise while the
 * pacer's min interval still caps the report rate. Triggers are 0..1023,
 * so >>2 fits one byte. 13 bytes total, within report_pacer_t.last[16]. */
#define WIRELESS_SIGNATURE_SIZE 13u
static void wireless_input_signature(const pro_input_t *in, uint8_t out[WIRELESS_SIGNATURE_SIZE]) {
    const uint16_t axes[4] = {in->lx, in->ly, in->rx, in->ry};
    out[0] = in->btn_right;
    out[1] = in->btn_shared;
    out[2] = in->btn_left;
    for (unsigned i = 0; i < 4; ++i) {
        out[3 + 2 * i] = (uint8_t)(axes[i] >> 2);
        out[4 + 2 * i] = (uint8_t)(axes[i] >> 10);
    }
    out[11] = (uint8_t)(in->lt >> 2);
    out[12] = (uint8_t)(in->rt >> 2);
}
static int wireless_signature_changed(const uint8_t a[WIRELESS_SIGNATURE_SIZE],
                                      const uint8_t b[WIRELESS_SIGNATURE_SIZE]) {
    for (unsigned i = 0; i < WIRELESS_SIGNATURE_SIZE; ++i)
        if (a[i] != b[i])
            return 1;
    return 0;
}

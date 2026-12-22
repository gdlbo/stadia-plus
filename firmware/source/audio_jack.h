#pragma once
#include <stdint.h>
/* Poll every 100ms. Removal/read failure closes output immediately; insertion
 * requires two consecutive successful observations. Faults never retry until
 * an observed removal/reinsertion or a new AVDTP START resets the latch. */
typedef struct {
    uint8_t present, confirm, fault;
    uint32_t changes;
} audio_jack_t;
static int audio_jack_step(audio_jack_t *s, int read_ok, int inserted) {
    uint8_t old = s->present;
    if (!read_ok || !inserted) {
        s->present = s->confirm = 0u;
        if (read_ok)
            s->fault = 0u;
    } else if (s->confirm < 2u) {
        if (++s->confirm == 2u)
            s->present = 1u;
    }
    if (old != s->present) {
        ++s->changes;
        return s->present ? 1 : -1;
    }
    return 0;
}

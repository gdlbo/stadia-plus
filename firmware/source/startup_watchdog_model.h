#ifndef STADIA_STARTUP_WATCHDOG_MODEL_H
#define STADIA_STARTUP_WATCHDOG_MODEL_H

#include <stdint.h>

/* Offline policy model. A real watchdog would need an independent clock and
 * reset source; a controller loop cannot detect that it has itself hung. */
enum { STARTUP_WATCHDOG_TIMEOUT_US = 2000000 };

typedef struct {
    uint32_t last_progress_us;
    uint8_t armed;
    uint8_t timed_out;
} startup_watchdog_t;

static inline void startup_watchdog_init(startup_watchdog_t *state) {
    *state = (startup_watchdog_t){0};
}

static inline int startup_watchdog_expired(const startup_watchdog_t *state, uint32_t now_us) {
    return state->timed_out || (state->armed && (uint32_t)(now_us - state->last_progress_us) >=
                                                    STARTUP_WATCHDOG_TIMEOUT_US);
}

/* Only acknowledge a completed loop. A late acknowledgement cannot erase a timeout. */
static inline int startup_watchdog_progress(startup_watchdog_t *state, uint32_t now_us) {
    if (startup_watchdog_expired(state, now_us)) {
        state->timed_out = 1;
        return 0;
    }
    state->last_progress_us = now_us;
    state->armed = 1;
    return 1;
}

#endif

#pragma once
#include <stdint.h>
#include "controller_profile.h"

/* Durations are GPT microseconds, not main-loop ticks. uint32 subtraction is
 * intentional: all deadlines are shorter than half a 32-bit timer wrap. */
#define UX_DEBOUNCE_US 20000u
#define UX_TAP_MAX_US 450000u
#define UX_CLICK_GAP_US 400000u
#define UX_SHOW_HOLD_US 1000000u
#define UX_SELECT_HOLD_US 3000000u
#define UX_SELECT_TIMEOUT_US 15000000u

enum {
    UX_SHOW = 1u,
    UX_DISCONNECT = 2u,
    UX_SELECT_ENTER = 8u,
    UX_SELECT_COMMIT = 16u,
    UX_SELECT_CANCEL = 32u
};
enum { UX_FACE_A = 1u, UX_FACE_B = 2u, UX_FACE_X = 4u, UX_FACE_Y = 8u };
typedef struct {
    uint8_t flags, profile;
} assistant_event_t;
typedef struct {
    uint32_t raw_at, pressed_at, released_at, quiet_at, selection_at, show_at;
    uint32_t face_at, inputs_release_at;
    uint8_t raw_down, down, clicks, press_clicks, hold_consumed;
    uint8_t ignore_until_release, quiet_lock;
    uint8_t selecting, face_armed, consume_inputs;
    uint8_t showing, show_profile;
    uint8_t face_raw, face_stable, inputs_releasing;
} assistant_ui_t;

static void assistant_ui_rearm(assistant_ui_t *s, uint32_t now, int down, uint8_t faces) {
    *s = (assistant_ui_t){0};
    s->raw_at = s->pressed_at = s->released_at = now;
    s->raw_down = s->down = down ? 1u : 0u;
    s->ignore_until_release = down ? 1u : 0u;
    s->hold_consumed = down ? 1u : 0u;
    s->face_raw = s->face_stable = faces;
    s->face_at = now;
    s->consume_inputs = 1u; /* Require a stable all-buttons-up interval after actions. */
}

static void assistant_ui_cancel(assistant_ui_t *s) {
    s->selecting = s->showing = s->clicks = 0u;
    s->hold_consumed = 1u;
}

static void assistant_ui_show(assistant_ui_t *s, uint32_t now, uint8_t profile) {
    s->showing = 1u;
    s->show_profile = profile;
    s->show_at = now;
}

static assistant_event_t assistant_ui_step(assistant_ui_t *s, uint32_t now, int raw_down,
                                           uint8_t faces, int blocked, uint8_t current_profile) {
    assistant_event_t e = {0};
    uint8_t raw = raw_down ? 1u : 0u;
    if (faces != s->face_raw) {
        s->face_raw = faces;
        s->face_at = now;
    }
    if ((uint32_t)(now - s->face_at) >= UX_DEBOUNCE_US)
        s->face_stable = s->face_raw;
    if (raw != s->raw_down) {
        s->raw_down = raw;
        s->raw_at = now;
    }
    uint8_t press = 0u, release = 0u;
    if (s->down != s->raw_down && (uint32_t)(now - s->raw_at) >= UX_DEBOUNCE_US) {
        s->down = s->raw_down;
        press = s->down;
        release = !s->down;
    }
    if (s->consume_inputs) {
        if (s->raw_down || s->down || faces) {
            s->inputs_releasing = 0u;
        } else if (!s->inputs_releasing) {
            s->inputs_releasing = 1u;
            s->inputs_release_at = now;
        } else if ((uint32_t)(now - s->inputs_release_at) >= UX_DEBOUNCE_US)
            s->consume_inputs = 0u;
    }
    if (blocked) {
        if (s->selecting) {
            e.flags = UX_SELECT_CANCEL;
            s->consume_inputs = 1u;
            s->inputs_releasing = 0u;
        }
        assistant_ui_cancel(s);
        if (s->raw_down || s->down)
            s->ignore_until_release = 1u;
        return e;
    }
    if (s->ignore_until_release) {
        if (!s->raw_down && !s->down)
            s->ignore_until_release = 0u;
        return e;
    }
    if (s->quiet_lock) {
        if (press || release)
            s->quiet_at = now;
        if (!s->raw_down && !s->down && (uint32_t)(now - s->quiet_at) >= UX_CLICK_GAP_US)
            s->quiet_lock = 0u;
        return e;
    }
    if (s->selecting) {
        if ((uint32_t)(now - s->selection_at) >= UX_SELECT_TIMEOUT_US) {
            s->selecting = 0u;
            s->consume_inputs = 1u;
            s->inputs_releasing = 0u;
            e.flags = UX_SELECT_CANCEL;
        } else if (!faces && !s->face_stable) {
            s->face_armed = 1u;
        } else if (s->face_armed && s->face_stable) {
            s->face_armed = 0u;
            uint8_t chosen = s->face_stable;
            if ((chosen & (chosen - 1u)) == 0u) {
                if (chosen == UX_FACE_A) {
                    if (STADIA_BLE_PROFILE) {
                        e.flags = UX_SELECT_COMMIT;
                        e.profile = PROFILE_STADIA_BLE;
                    } else
                        e.flags = UX_SELECT_CANCEL;
                } else if (chosen == UX_FACE_X) {
                    e.flags = UX_SELECT_COMMIT;
                    e.profile = PROFILE_XBOX;
                } else if (chosen == UX_FACE_Y) {
                    e.flags = UX_SELECT_COMMIT;
                    e.profile = PROFILE_SWITCH;
                } else if (chosen == UX_FACE_B && PROFILE_COUNT > PROFILE_STADIA) {
                    e.flags = UX_SELECT_COMMIT;
                    e.profile = PROFILE_STADIA;
                }
                if (e.flags) {
                    s->selecting = 0u;
                    s->consume_inputs = 1u;
                    s->inputs_releasing = 0u;
                }
            }
        }
        if (e.flags) {
            s->clicks = 0u;
            s->hold_consumed = 1u;
            s->ignore_until_release = s->down || s->raw_down;
        }
        return e;
    }

    /* A raw press already inside the gap gets its debounce time to complete.
     * Wait for the burst to end before triple-click, preserving five-click sleep. */
    int pending_press = s->raw_down && (uint32_t)(s->raw_at - s->released_at) < UX_CLICK_GAP_US;
    if (!s->down && !release && s->clicks && (uint32_t)(now - s->released_at) >= UX_CLICK_GAP_US &&
        !pending_press) {
        if (s->clicks == 3u)
            e.flags |= UX_DISCONNECT;
        s->clicks = 0u;
    }
    if (press) {
        s->pressed_at = now;
        s->press_clicks = s->clicks;
        s->hold_consumed = 0u;
    }
    if (s->down && !s->hold_consumed) {
        uint32_t held = now - s->pressed_at;
        if (s->press_clicks == 1u && held >= UX_SELECT_HOLD_US) {
            s->selecting = 1u;
            s->selection_at = now;
            s->face_armed = faces == 0u && s->face_stable == 0u;
            s->consume_inputs = 1u;
            s->inputs_releasing = 0u;
            s->showing = 0u;
            s->clicks = 0u;
            s->hold_consumed = 1u;
            e.flags |= UX_SELECT_ENTER;
        } else if (s->press_clicks == 0u && held >= UX_SHOW_HOLD_US) {
            assistant_ui_show(s, now, current_profile);
            s->hold_consumed = 1u;
            s->clicks = 0u;
            e.flags |= UX_SHOW;
        } else if (s->press_clicks >= 2u && held >= UX_SHOW_HOLD_US) {
            s->hold_consumed = 1u;
            s->clicks = 0u;
        }
    }
    if (release) {
        if (!s->hold_consumed && (uint32_t)(now - s->pressed_at) <= UX_TAP_MAX_US) {
            s->clicks = (uint8_t)(s->press_clicks + 1u);
            s->released_at = now;
        } else
            s->clicks = 0u;
    }
    return e;
}

/* Non-blocking explicit UX animation. Caller uses a minimum visible brightness
 * while overridden; the saved ordinary brightness (including zero) is untouched. */
static int assistant_ui_led(assistant_ui_t *s, uint32_t now, uint8_t *orange, uint8_t *white) {
    *orange = *white = 0u;
    if (s->selecting) {
        if (((now - s->selection_at) % 500000u) < 250000u)
            *orange = 255u;
        return 1;
    }
    if (!s->showing)
        return 0;
    uint32_t elapsed = now - s->show_at;
    if (elapsed < 120000u)
        return 1; /* Leading dark gap makes a steady LED visibly blink. */
    uint32_t phase = elapsed - 120000u;
    uint32_t pulses = (s->show_profile == PROFILE_XBOX ||
                       (STADIA_BLE_PROFILE && s->show_profile == PROFILE_STADIA_BLE))
                          ? 2u
                          : 1u;
    if (STADIA_DS_PC && s->show_profile == PROFILE_DS)
        pulses = 3;
    if (phase >= pulses * 360000u) {
        s->showing = 0u;
        return 0;
    }
    if ((phase % 360000u) < 180000u) {
        if (s->show_profile == PROFILE_STADIA ||
            (STADIA_BLE_PROFILE && s->show_profile == PROFILE_STADIA_BLE &&
             !(STADIA_A15 && g_xbox_ble)))
            *white = 255u;
        else
            *orange = 255u;
    }
    return 1;
}

typedef struct {
    uint32_t pressed_at, released_at;
    uint8_t active, fired, inhibited, release_wait;
} pair_reset_chord_t;

/* Physical Guide+top Y. Consume until BOTH buttons have been stably released;
 * trigger once after debounce, independent of Nintendo logical ABXY mapping. */
static int pair_reset_chord_step(pair_reset_chord_t *s, uint32_t now, int guide, int top_y,
                                 int blocked) {
    if (!guide && !top_y) {
        if (!s->release_wait) {
            s->release_wait = 1u;
            s->released_at = now;
        } else if ((uint32_t)(now - s->released_at) >= UX_DEBOUNCE_US)
            *s = (pair_reset_chord_t){0};
        return 0;
    }
    s->release_wait = 0u;
    if (blocked) {
        if (guide && top_y) {
            s->active = 1u;
            s->inhibited = 1u;
        }
        s->pressed_at = now;
        return 0;
    }
    if (s->fired || s->inhibited)
        return 0;
    if (guide && top_y) {
        if (!s->active) {
            s->active = 1u;
            s->pressed_at = now;
        } else if ((uint32_t)(now - s->pressed_at) >= UX_DEBOUNCE_US) {
            s->fired = 1u;
            return 1;
        }
    } else
        s->pressed_at = now;
    return 0;
}

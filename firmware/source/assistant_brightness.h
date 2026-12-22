#pragma once
#include "assistant_ux.h"
#include "led_control.h"

/* Run before Assistant gesture recognition. A brightness chord blocks the
 * gesture machine through Assistant release, including when the arrow comes
 * up first. Selecting a mode takes priority: arrows must not cancel selection.
 * led_chord_step retains arrow masking through release and one-step-per-tap.
 */
static int assistant_brightness_step(led_chord_t *light, int assistant, int guide, int up, int down,
                                     int capture, int physical_x, int selecting,
                                     int *block_gesture) {
    int result =
        led_chord_step(light, assistant, up, down, guide || capture || physical_x || selecting);
    *block_gesture = light->guide_latched || light->masked_directions ||
                     (!selecting && assistant && (up || down));
    return result;
}

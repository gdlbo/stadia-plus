#include <assert.h>
#include <stdint.h>
#include "audio_rumble.h"

static void feed_sine(audio_rumble_t *a, int frames, int32_t amp, int period) {
    /* Square-ish low tone: sign flips every half period. */
    for (int i = 0; i < frames; i++) {
        int16_t v = (int16_t)(((i / (period / 2)) % 2) ? -amp : amp);
        audio_rumble_feed(a, v, v);
    }
}

int main(void) {
    audio_rumble_t a;
    uint8_t out[2];

    /* Silence stays gated to zero. */
    audio_rumble_reset(&a);
    feed_sine(&a, 384, 0, 960);
    audio_rumble_window(&a, out);
    assert(out[0] == 0 && out[1] == 0);

    /* Loud low tone drives both motors, capped below full power. */
    audio_rumble_reset(&a);
    for (int w = 0; w < 10; w++) {
        feed_sine(&a, 384, 32767, 960); /* 50 Hz at 48 kHz */
        audio_rumble_window(&a, out);
    }
    assert(out[0] > 30 && out[0] <= AUDIO_RUMBLE_MAX_PCT);
    assert(out[1] == out[0]);

    /* Envelope decays across silent windows instead of chopping. The
     * first silent window still sees the low-pass tail, so allow a few. */
    uint8_t before = out[0];
    for (int w = 0; w < 4 && out[0] >= before; w++) {
        feed_sine(&a, 384, 0, 960);
        audio_rumble_window(&a, out);
    }
    assert(out[0] < before && out[0] > 0);
    for (int w = 0; w < 10; w++) {
        feed_sine(&a, 384, 0, 960);
        audio_rumble_window(&a, out);
    }
    assert(out[0] == 0);

    /* High frequencies are filtered out: 6 kHz at full scale barely
     * registers next to the 50 Hz tone above. */
    audio_rumble_reset(&a);
    for (int w = 0; w < 10; w++) {
        feed_sine(&a, 384, 32767, 8);
        audio_rumble_window(&a, out);
    }
    assert(out[0] < 10);

    /* Channels stay separate. */
    audio_rumble_reset(&a);
    for (int w = 0; w < 10; w++) {
        for (int i = 0; i < 384; i++) {
            int16_t v = (int16_t)(((i / 480) % 2) ? -32767 : 32767);
            audio_rumble_feed(&a, v, 0);
        }
        audio_rumble_window(&a, out);
    }
    assert(out[0] > 30 && out[1] == 0);

    /* Feeding far past one window without closing it stays bounded. */
    audio_rumble_reset(&a);
    feed_sine(&a, 200000, 32767, 960);
    audio_rumble_window(&a, out);
    assert(out[0] <= AUDIO_RUMBLE_MAX_PCT && a.count == 0);

    /* Gating: option, DualSense profile, host rumble, PCM haptics. */
    assert(audio_rumble_allowed(1, 0, 0, 0, 0));
    assert(!audio_rumble_allowed(0, 0, 0, 0, 0));
    assert(!audio_rumble_allowed(1, 1, 0, 0, 0));
    assert(!audio_rumble_allowed(1, 0, 50, 0, 0));
    assert(!audio_rumble_allowed(1, 0, 0, 50, 0));
    assert(!audio_rumble_allowed(1, 0, 0, 0, 1));
    return 0;
}

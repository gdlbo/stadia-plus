#pragma once
#include <stdint.h>
#define A2DP_PCM_FRAMES 8192u
_Static_assert((A2DP_PCM_FRAMES & (A2DP_PCM_FRAMES - 1u)) == 0u, "PCM ring power of two");
typedef struct {
    volatile uint32_t write, read, prefilled, underruns, played, corrections;
    uint16_t gain;
} audio_pcm_state_t;
static inline void audio_pcm_barrier(void) {
#if defined(__arm__) || defined(__thumb__)
    __asm__ volatile("dmb sy" ::: "memory");
#else
    __asm__ volatile("" ::: "memory");
#endif
}
/* Main-only producer. IRQ can advance read, making a conservative free-space
 * estimate safe; it never changes write. Publish only after filling all samples. */
static int audio_pcm_put(audio_pcm_state_t *s, int16_t ring[A2DP_PCM_FRAMES][2], const int16_t *p,
                         uint32_t frames) {
    uint32_t w = s->write, r = s->read;
    if (frames > A2DP_PCM_FRAMES || w - r > A2DP_PCM_FRAMES - frames)
        return -1;
    for (uint32_t i = 0; i < frames; ++i) {
        ring[(w + i) & (A2DP_PCM_FRAMES - 1u)][0] = p[i * 2] / 4;
        ring[(w + i) & (A2DP_PCM_FRAMES - 1u)][1] = p[i * 2 + 1] / 4;
    }
    audio_pcm_barrier();
    s->write = w + frames;
    return 0;
}
/* IRQ-only consumer. Empty means silence and rebuffer, never a stale sample
 * loop. Fade in after buffering; coarse one-frame slips bound clock drift on
 * longer sessions without retuning PLL4 or allowing the ring to grow forever. */
static void audio_pcm_next(audio_pcm_state_t *s, int16_t ring[A2DP_PCM_FRAMES][2], int16_t *l,
                           int16_t *r) {
    uint32_t at = s->read, available = s->write - at;
    *l = *r = 0;
    if (!s->prefilled) {
        s->gain = 0;
        return;
    }
    if (!available || available > A2DP_PCM_FRAMES) {
        ++s->underruns;
        s->prefilled = 0;
        s->gain = 0;
        return;
    }
    audio_pcm_barrier();
    if (s->gain < 256u)
        ++s->gain;
    *l = (int16_t)((int32_t)ring[at & (A2DP_PCM_FRAMES - 1u)][0] * s->gain / 256);
    *r = (int16_t)((int32_t)ring[at & (A2DP_PCM_FRAMES - 1u)][1] * s->gain / 256);
    ++s->played;
    uint32_t consume = 1;
    if ((s->played & 1023u) == 0u) {
        if (available > 6144u) {
            consume = 2u;
            ++s->corrections;
        } else if (available < 512u) {
            consume = 0u;
            ++s->corrections;
        }
    }
    audio_pcm_barrier();
    s->read = at + consume;
}

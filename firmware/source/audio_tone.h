#pragma once
#include <stdint.h>
#include <stddef.h>

/* A2: explicitly requested LOCAL test only, not Bluetooth media playback.
 * 48 kHz, 16-bit stereo, 1 kHz left then right; -18 dBFS PCM peak and a
 * fixed -24 dB headphone setting. No user-controlled gain in this experiment.
 * Hardware turn-on transients remain UNVALIDATED: test with headphones OFF ears.
 */
#define AUDIO_TONE_RATE 48000u
#define AUDIO_TONE_WARM 2400u
#define AUDIO_TONE_CHANNEL_FRAMES 12000u
#define AUDIO_TONE_GAP 4800u
#define AUDIO_TONE_TOTAL (AUDIO_TONE_WARM * 2u + AUDIO_TONE_CHANNEL_FRAMES * 2u + AUDIO_TONE_GAP)
#define AUDIO_TONE_HP 0x21u /* WM8904: code 33 - 57 = -24 dB */
#define AUDIO_TONE_HP_MUTED (0x180u | AUDIO_TONE_HP)
#define AUDIO_TONE_HP_OPEN (0x80u | AUDIO_TONE_HP)

typedef struct {
    void *ctx;
    int (*read)(void *, uint8_t, uint16_t *);
    int (*write)(void *, uint8_t, uint16_t);
    int (*wait_ms)(void *, uint32_t); /* bounded delay; nonzero also means abort */
} audio_tone_codec_io_t;

/* Register sequencing is based on NXP's BSD-3-Clause WM8904 reference driver,
 * with fixed low gain, DAC-only routing and bounded waits. See third-party notice.
 * Nothing is written until the caller has confirmed ID, jack, idle BT and clocks.
 */
static int audio_tone_codec_prepare(const audio_tone_codec_io_t *io, uint8_t *failed_reg) {
    uint16_t id = 0u;
    *failed_reg = 0u;
    if (io->read(io->ctx, 0u, &id) != 0 || id != 0x8904u)
        return -1;
#define TONE_WRITE(r, v)                                                                           \
    do {                                                                                           \
        *failed_reg = (r);                                                                         \
        if (io->write(io->ctx, (r), (v)) != 0)                                                     \
            return -1;                                                                             \
    } while (0)
    TONE_WRITE(0x00u, 0u); /* software reset of codec, NOT controller/flash */
    TONE_WRITE(0x39u, AUDIO_TONE_HP_MUTED);
    TONE_WRITE(0x3au, AUDIO_TONE_HP_MUTED);
    TONE_WRITE(0x21u, 0x0048u); /* DAC muted */
    TONE_WRITE(0x16u, 0x000fu); /* SYSCLK from MCLK, for startup sequencer */
    TONE_WRITE(0x6cu, 0x0100u);
    TONE_WRITE(0x6fu, 0x0100u); /* default headphone startup sequence */
    int ready = 0;
    *failed_reg = 0x70u;
    for (unsigned tries = 0u; tries < 500u; ++tries) {
        uint16_t busy = 0u;
        if (io->read(io->ctx, 0x70u, &busy) != 0)
            return -1;
        if (!(busy & 1u)) {
            ready = 1;
            break;
        }
        if (io->wait_ms(io->ctx, 1u) != 0)
            return -1;
    }
    if (!ready)
        return -1;
    /* Re-apply mute after the sequencer, before selecting any digital source. */
    TONE_WRITE(0x39u, AUDIO_TONE_HP_MUTED);
    TONE_WRITE(0x3au, AUDIO_TONE_HP_MUTED);
    TONE_WRITE(0x21u, 0x0048u);
    TONE_WRITE(0x16u, 0u);      /* change format with SYSCLK disabled */
    TONE_WRITE(0x14u, 0xa45fu); /* MCLK/2 per reference driver erratum workaround */
    TONE_WRITE(0x15u, 0x0405u); /* 12.288 MHz/2 /48 kHz = 128fs, sample-rate code 5 */
    TONE_WRITE(0x18u, 0x0050u); /* stereo AIF DAC source, no ADC loopback */
    TONE_WRITE(0x19u, 0x0002u); /* I2S, 16-bit, codec is BCLK slave */
    TONE_WRITE(0x1bu, 0x0020u); /* 32 BCLK per stereo frame; LRCLK input */
    TONE_WRITE(0x1eu, 0x01c0u); /* DAC digital volume 0 dB, VU */
    TONE_WRITE(0x1fu, 0x01c0u);
    TONE_WRITE(0x0cu, 0u);      /* no input PGA */
    TONE_WRITE(0x0fu, 0u);      /* no line outputs */
    TONE_WRITE(0x12u, 0x000cu); /* DAC L/R only; ADC/microphone disabled */
    TONE_WRITE(0x0eu, 0x0003u); /* headphone PGAs */
    TONE_WRITE(0x3du, 0u);      /* headphone/line source is DAC, NOT analog bypass */
    TONE_WRITE(0x43u, 0x0003u); /* headphone DC servos */
    TONE_WRITE(0x5au, 0x00ffu); /* headphone startup/output stages */
    TONE_WRITE(0x68u, 0x0001u); /* dynamic charge pump power */
    TONE_WRITE(0x62u, 0x0001u);
    TONE_WRITE(0x16u, 0x1007u); /* MCLK source, SYSCLK/DSP/TOCLK on */
    *failed_reg = 0xffu;
#undef TONE_WRITE
    return io->wait_ms(io->ctx, 20u);
}

static int audio_tone_codec_unmute(const audio_tone_codec_io_t *io) {
    if (io->write(io->ctx, 0x39u, AUDIO_TONE_HP_OPEN) != 0)
        return -1;
    if (io->write(io->ctx, 0x3au, AUDIO_TONE_HP_OPEN) != 0)
        return -1;
    return io->write(io->ctx, 0x21u, 0x0040u);
}

/* Try EVERY shutdown operation even if one fails, including on partial startup.
 * A failed I2C transaction cannot guarantee analog mute: report it explicitly. */
static int audio_tone_codec_stop(const audio_tone_codec_io_t *io) {
    static const struct {
        uint8_t reg;
        uint16_t value;
    } stop[] = {{0x39u, AUDIO_TONE_HP_MUTED},
                {0x3au, AUDIO_TONE_HP_MUTED},
                {0x21u, 0x0048u},
                {0x6fu, 0x0200u}, /* abort any startup sequencer before powering down */
                {0x5au, 0u},
                {0x43u, 0u},
                {0x0eu, 0u},
                {0x0fu, 0u},
                {0x0cu, 0u},
                {0x12u, 0u},
                {0x62u, 0u},
                {0x16u, 0u},
                {0x6cu, 0u}};
    int rc = 0;
    for (unsigned i = 0u; i < sizeof(stop) / sizeof(stop[0]); ++i)
        if (io->write(io->ctx, stop[i].reg, stop[i].value) != 0)
            rc = -1;
    static const uint8_t off_regs[] = {0x0cu, 0x0eu, 0x0fu, 0x12u, 0x43u, 0x5au, 0x62u, 0x16u};
    for (unsigned i = 0u; i < sizeof(off_regs); ++i) {
        uint16_t v = 0xffffu;
        if (io->read(io->ctx, off_regs[i], &v) != 0 || v != 0u)
            rc = -1;
    }
    for (uint8_t reg = 0x39u; reg <= 0x3au; ++reg) {
        uint16_t v = 0u;
        if (io->read(io->ctx, reg, &v) != 0 || !(v & 0x100u))
            rc = -1;
    }
    return rc;
}

static int16_t audio_tone_sample(uint32_t n) {
    static const int16_t wave[48] = {
        0,     535,   1060,  1567,  2048,  2493,  2896,  3250,  3547,  3784,  3956,  4061,
        4096,  4061,  3956,  3784,  3547,  3250,  2896,  2493,  2048,  1567,  1060,  535,
        0,     -535,  -1060, -1567, -2048, -2493, -2896, -3250, -3547, -3784, -3956, -4061,
        -4096, -4061, -3956, -3784, -3547, -3250, -2896, -2493, -2048, -1567, -1060, -535};
    if (n >= AUDIO_TONE_CHANNEL_FRAMES)
        return 0;
    uint32_t envelope = n;
    if (envelope > AUDIO_TONE_CHANNEL_FRAMES - 1u - n)
        envelope = AUDIO_TONE_CHANNEL_FRAMES - 1u - n;
    if (envelope > 240u)
        envelope = 240u; /* 5 ms fade in/out */
    return (int16_t)((int32_t)wave[n % 48u] * (int32_t)envelope / 240);
}

static __attribute__((unused)) void audio_tone_frame(uint32_t n, int16_t *l, int16_t *r) {
    *l = *r = 0;
    if (n < AUDIO_TONE_WARM)
        return;
    n -= AUDIO_TONE_WARM;
    if (n < AUDIO_TONE_CHANNEL_FRAMES) {
        *l = audio_tone_sample(n);
        return;
    }
    n -= AUDIO_TONE_CHANNEL_FRAMES;
    if (n < AUDIO_TONE_GAP)
        return;
    n -= AUDIO_TONE_GAP;
    if (n < AUDIO_TONE_CHANNEL_FRAMES)
        *r = audio_tone_sample(n);
}

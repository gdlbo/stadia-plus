#pragma once
#include "oi_codec_sbc.h"
#include "audio_pcm.h"
#include "audio_jack.h"
static audio_jack_t g_audio_jack;
#if STADIA_JACK_ROUTE
static int audio_route_jack_present(void) {
    return g_audio_jack.present;
}
static uint32_t audio_route_now(void) {
    return ux_now_us();
}
void audio_route_connect(unsigned channel) {
    if (channel < 3u || channel > 4u || g_bt.l2cap_open[channel])
        return;
    g_bt.l2cap_open[channel] = 1u; /* reserve against an incoming duplicate */
    g_bt.l2cap_host_cid[channel] = 0;
    g_bt.l2cap_cfg_rx[channel] = g_bt.l2cap_cfg_tx[channel] = 0;
    l2cap_send_conn_req(0x19u, (uint16_t)(0x40u + channel));
}
void audio_route_disconnect(void) {
    a2dp_clear_stream();
    for (unsigned idx = 4u; idx >= 3u; --idx) {
        uint16_t remote = g_bt.l2cap_host_cid[idx];
        if (g_bt.connected && g_bt.l2cap_open[idx] && remote) {
            uint8_t data[] = {(uint8_t)remote, (uint8_t)(remote >> 8), (uint8_t)(0x40u + idx), 0};
            l2cap_send_sig(6u, l2cap_next_sig_id(), data, sizeof(data));
        }
        g_bt.l2cap_host_cid[idx] = 0;
        g_bt.l2cap_open[idx] = 0;
        g_bt.l2cap_cfg_rx[idx] = g_bt.l2cap_cfg_tx[idx] = 0;
    }
    g_a2dp.signal_cid = g_a2dp.media_cid = 0;
    g_a2dp.state = A2DP_IDLE;
    g_a2dp.configured = 0;
}
void audio_route_stop_pending(void) {
    g_audio_route.stage = ROUTE_IDLE;
    g_audio_route.pending = 0;
    g_audio_route.attempted = 1;
}
int audio_route_play(void) {
    return a2dp_output_start();
}
#endif

typedef struct {
    int16_t pcm[A2DP_PCM_FRAMES][2];
    OI_CODEC_SBC_DECODER_CONTEXT decoder;
    OI_CODEC_SBC_CODEC_DATA_STEREO data;
    int16_t decoded[256];
} a2dp_buffers_t;
/* Explicitly initialized by the caller, separate from the USB DMA 2 KiB.
 * OCRAM is CPU-only here; no cache/DMA coherency assumption is required. */
static a2dp_buffers_t g_a2dp_buffers __attribute__((section(".audio_buffers"), aligned(32)));
static audio_pcm_state_t g_pcm;
#define g_pcm_write g_pcm.write
#define g_pcm_read g_pcm.read
#define g_audio_prefilled g_pcm.prefilled
#define g_audio_underruns g_pcm.underruns
#define g_audio_played g_pcm.played
static volatile uint32_t g_audio_running, g_audio_fifo_errors, g_audio_irq_calls;
static uint32_t g_audio_dropped, g_audio_last_frame, g_audio_jack_at;
static uint8_t g_audio_shutdown_error, g_audio_failed_reg;
static volatile uint8_t g_audio_fault;
static const char *g_audio_status = "NOT_STARTED";
static uint32_t g_audio_decode_status;
static audio_tone_hw_t g_audio_hw;

static int a2dp_codec_read(void *ctx, uint8_t reg, uint16_t *v) {
    (void)ctx;
    return audio_probe_codec_read(LPI2C1_BASE, reg, v);
}
static int a2dp_codec_write(void *ctx, uint8_t reg, uint16_t v) {
    (void)ctx;
    return audio_tone_codec_write(LPI2C1_BASE, reg, v);
}
static int a2dp_codec_wait(void *ctx, uint32_t ms) {
    (void)ctx;
    uint32_t start = ux_now_us();
    for (uint32_t n = 0; n < 1000000u; ++n) {
        usb_cdc_poll();
        lpuart3_drain_rx();
        if ((uint32_t)(ux_now_us() - start) >= ms * 1000u)
            return 0;
    }
    return -1;
}
static const audio_tone_codec_io_t k_a2dp_io = {0, a2dp_codec_read, a2dp_codec_write,
                                                a2dp_codec_wait};

void SAI1_Audio_IRQHandler(void) {
    ++g_audio_irq_calls;
    if (!g_audio_running) {
        TONE_TCSR = 0;
        return;
    }
    uint32_t csr = TONE_TCSR;
    if (csr & TONE_TCSR_ERRORS) {
        ++g_audio_fifo_errors;
        if (g_audio_fifo_errors > 8u) {
            g_audio_fault = 1u;
            TONE_TCSR = 0u;
            return;
        }
        TONE_TCSR = TONE_TCSR_ENABLE | (1u << 8) | TONE_TCSR_ERRORS;
    }
    uint32_t used = audio_tone_hw_fifo();
    if (used > 32u) {
        g_audio_fault = 1u;
        TONE_TCSR = 0;
        return;
    }
    unsigned count = (32u - used) / 2u;
    /* One consumer (IRQ), one producer (main). 32-bit indices atomic on M7.
     * Always publish samples before write index; never rewrite consumer index
     * from main while the IRQ is enabled. No memory allocator in the IRQ. */
    for (unsigned n = 0; n < count; ++n) {
        int16_t l = 0, right = 0;
        audio_pcm_next(&g_pcm, g_a2dp_buffers.pcm, &l, &right);
        audio_tone_hw_frame(l, right);
    }
    __asm__ volatile("dsb sy" ::: "memory");
}

static void audio_hardware_stop(void) {
    if (!g_audio_hw.owned)
        return;
    REG32(0xe000e184u) = 1u << 24; /* NVIC ICER1: SAI1 IRQ56 */
    __asm__ volatile("dsb sy\nisb sy" ::: "memory");
    g_audio_running = 0u;
    TONE_TCSR = 0u;
    REG32(0xe000e284u) = 1u << 24;
    if (audio_tone_codec_stop(&k_a2dp_io) != 0) {
        g_audio_shutdown_error = 1u;
        g_audio_status = "CLEANUP_FAILED";
    } else if ((g_audio_status[0] == 'P' && g_audio_status[1] == 'L' && g_audio_status[2] == 'A') ||
               g_audio_status[0] == 'B')
        g_audio_status = "STOPPED";
    audio_tone_hw_restore(&g_audio_hw);
    g_pcm_write = g_pcm_read = 0u;
    g_audio_prefilled = 0u;
    g_pcm.gain = 0;
}

#if STADIA_A16
static uint8_t wired_owner, wired_haptic[2], wired_effect_active;
/* PCM haptics envelope accumulators: peak + sum of squares per channel
 * over the poll window, plus the decaying envelope state. */
static uint32_t wired_haptic_sumsq[2], wired_haptic_count;
static uint8_t wired_haptic_env[2];
static uint32_t wired_effect_at, wired_jack_at, wired_media_at;
/* Audio-to-rumble state (audio_rumble.h): taps the headphone channels
 * while the option is on and the host sends no rumble of its own. */
static audio_rumble_t g_audio_rumble;
static uint8_t audio_rumble_active;
static uint32_t audio_rumble_at;
static int audio_rumble_now_allowed(void) {
    /* Tournament lock disables it like turbo and macros. */
    return !(g_options & STADIA_OPT_TOURNAMENT_LOCK) &&
           audio_rumble_allowed((g_options & STADIA_OPT_AUDIO_RUMBLE) != 0u,
                                g_controller_profile == PROFILE_DS, g_rumble_classic[0],
                                g_rumble_classic[1], wired_effect_active);
}
static void audio_rumble_stop(void) {
    if (audio_rumble_active) {
        bt_set_haptics(0, 0);
        audio_rumble_active = 0;
    }
    audio_rumble_reset(&g_audio_rumble);
}
static void wired_release(void) {
    if (wired_owner) {
        audio_hardware_stop();
        wired_owner = 0;
    }
    if (wired_effect_active) {
        bt_set_haptics(0, 0);
        wired_effect_active = 0;
    }
    audio_rumble_stop();
    wired_haptic[0] = wired_haptic[1] = 0;
    wired_haptic_env[0] = wired_haptic_env[1] = 0;
    wired_haptic_sumsq[0] = wired_haptic_sumsq[1] = 0;
    wired_haptic_count = 0;
}
#endif
void a2dp_output_stop(void) {
#if STADIA_A16
    if (wired_owner)
        return;
#endif
    audio_hardware_stop();
}
static int a2dp_output_start_hardware(void) {
    if (g_audio_shutdown_error) {
        g_audio_status = "CLEANUP_ERROR_LATCHED";
        return -1;
    }
#if STADIA_A16
    if (!wired_owner) {
#endif
        if (!g_ux_timer_ready || !profile_has_audio(g_controller_profile)) {
            g_audio_status = "WRONG_PROFILE_OR_TIMER";
            return -1;
        }
        if (!g_bt.encrypted) {
            g_audio_status = "ENCRYPTION_REQUIRED";
            return -1;
        }
        if (DIAG_STATUS->bt_uart_baud_reg != AUDIO_PROBE_UART_REG) {
            g_audio_status = "FAST_UART_REQUIRED";
            return -1;
        }
#if STADIA_A16
    }
#endif
    uint32_t ipsr;
    __asm__ volatile("mrs %0, ipsr" : "=r"(ipsr));
    if (ipsr) {
        g_audio_status = "NON_THREAD_BOOT";
        return -1;
    }
    if (g_audio_running)
        return 0;
    uint8_t jack;
    uint16_t id;
    i2c_ensure_bus(0);
    if (lpi2c_read_reg(LPI2C1_BASE, 0x3bu, 0x0bu, &jack) || !(jack & 8u)) {
        g_audio_status = "JACK_REQUIRED";
        return -1;
    }
    if (audio_probe_codec_read(LPI2C1_BASE, 0, &id) || id != 0x8904) {
        g_audio_status = "CODEC_ID_FAILED";
        return -1;
    }
    int clock = audio_tone_hw_begin(&g_audio_hw);
    if (clock) {
        g_audio_status = clock == -2 ? "CLOCK_BUSY" : "PLL_TIMEOUT";
        return -1;
    }
    if (g_a2dp.frequency == 0x20u
#if STADIA_A16
        && !wired_owner
#endif
    ) {
        /* Owned PLL4: 24MHz*(30+1056/10000)/64 = 11.2896MHz for 44.1k.
         * Codec is still powered down, TX stopped, no active PCM at this point. */
        TONE_PLL = (1u << 16) | (1u << 12);
        TONE_NUM = 1056;
        TONE_DEN = 10000;
        TONE_PLL = 30u | (2u << 19) | (1u << 13) | (1u << 16);
        uint32_t at = ux_now_us();
        int locked = 0;
        for (uint32_t n = 0; n < 1000000u; ++n) {
            if (TONE_PLL & (1u << 31)) {
                locked = 1;
                break;
            }
            if ((uint32_t)(ux_now_us() - at) >= 100000u)
                break;
        }
        if (!locked) {
            g_audio_status = "PLL_44100_TIMEOUT";
            a2dp_output_stop();
            return -1;
        }
        TONE_PLL &= ~(1u << 16);
    }
    if (audio_tone_codec_prepare(&k_a2dp_io, &g_audio_failed_reg)) {
        g_audio_status = "CODEC_SETUP_FAILED";
        a2dp_output_stop();
        return -1;
    }
    g_a2dp_buffers.decoder = (OI_CODEC_SBC_DECODER_CONTEXT){0};
    /* OI Reset allocates pointers but does NOT clear synthesis history.
     * OCRAM is NOLOAD and can contain arbitrary/previous-stream samples. */
    memset(&g_a2dp_buffers.data, 0, sizeof(g_a2dp_buffers.data));
    if (OI_CODEC_SBC_DecoderReset(&g_a2dp_buffers.decoder, g_a2dp_buffers.data.data,
                                  sizeof(g_a2dp_buffers.data), 2, 2, 0) != 0) {
        g_audio_status = "DECODER_RESET_FAILED";
        a2dp_output_stop();
        return -1;
    }
    g_pcm = (audio_pcm_state_t){0};
    g_audio_underruns = g_audio_fifo_errors = g_audio_played = g_audio_dropped = 0;
    g_audio_irq_calls = 0;
    g_audio_fault = 0;
    g_audio_last_frame = g_audio_jack_at = ux_now_us();
    g_audio_decode_status = 0;
    g_audio_status = "BUFFERING";
    for (unsigned i = 0; i < 16u; ++i)
        audio_tone_hw_frame(0, 0);
    g_audio_running = 1;
    /* RAM images own the vector table at DTCM; NOR images execute the complete
     * table in place from the application slot. */
#if STADIA_NOR
    REG32(0xe000ed08u) = 0x60040000u;
#else
    REG32(0xe000ed08u) = 0x20000000u;
#endif
    ((volatile uint8_t *)0xe000e400u)[56] = 0x60; /* SAI1 priority */
    REG32(0xe000e284u) = 1u << 24;
    REG32(0xe000e104u) = 1u << 24;
    TONE_TCSR = TONE_TCSR_ENABLE | TONE_TCSR_ERRORS | (1u << 8); /* FIFO request IRQ */
    __asm__ volatile("msr basepri, %0" ::"r"(0u) : "memory");
    __asm__ volatile("dsb sy\nisb sy\ncpsie i" ::: "memory");
    return 0;
}

int a2dp_output_start(void) {
#if STADIA_A16
    if (wired_alt || wired_owner)
        return -1;
#endif
#if STADIA_JACK_AUDIO
    if (g_audio_shutdown_error || !g_ux_timer_ready || !profile_has_audio(g_controller_profile) ||
        !g_bt.encrypted || DIAG_STATUS->bt_uart_baud_reg != AUDIO_PROBE_UART_REG)
        return -1;
    /* Accept transport even with no jack. Keep the AVDTP session alive, consume
     * and validate media, but do not decode, power outputs or queue stale PCM. */
#if !STADIA_JACK_ROUTE
    g_audio_jack = (audio_jack_t){0};
#endif
    g_audio_jack_at = ux_now_us() - 100001u;
    g_audio_status = "WAITING_FOR_JACK";
    /* Already inserted: restore A3's setup-before-START-accept ordering. */
    uint8_t value = 0;
    if (lpi2c_read_reg(LPI2C1_BASE, 0x3bu, 0x0bu, &value) != 0) {
        g_audio_status = "JACK_READ_FAILED";
        return -1;
    }
    if (value & 8u) {
        if (a2dp_codec_wait(0, 20u) != 0)
            return -1;
        if (lpi2c_read_reg(LPI2C1_BASE, 0x3bu, 0x0bu, &value) != 0)
            return -1;
        if (value & 8u) {
            g_audio_jack.present = 1u;
            g_audio_jack.confirm = 2u;
            g_audio_jack.changes = 1u;
            return a2dp_output_start_hardware();
        }
    }
    return 0;
#else
    return a2dp_output_start_hardware();
#endif
}

int a2dp_decode_frame(const uint8_t *p, uint16_t n) {
#if STADIA_A16
    if (wired_owner)
        return 0;
#endif
    if (!g_audio_running) {
#if STADIA_JACK_AUDIO
        /* Fresh media rearms a no-media timeout, not a hardware fault. */
        if (g_audio_jack.present && !g_audio_jack.fault && !g_audio_shutdown_error) {
            if (a2dp_output_start_hardware() != 0) {
                g_audio_jack.fault = 1u;
                return -1;
            }
        } else
            return 0;
#else
        return -1;
#endif
    }
    const OI_BYTE *input = p;
    OI_UINT32 left = n, bytes = sizeof(g_a2dp_buffers.decoded);
    OI_STATUS result = OI_CODEC_SBC_DecodeFrame(&g_a2dp_buffers.decoder, &input, &left,
                                                g_a2dp_buffers.decoded, &bytes);
    if (result || left || bytes != 512u) {
        g_audio_decode_status = result ? (uint32_t)result : 0xffffffffu;
        memset(&g_a2dp_buffers.data, 0, sizeof(g_a2dp_buffers.data));
        (void)OI_CODEC_SBC_DecoderReset(&g_a2dp_buffers.decoder, g_a2dp_buffers.data.data,
                                        sizeof(g_a2dp_buffers.data), 2, 2, 0);
        return -1;
    }
    if (audio_pcm_put(&g_pcm, g_a2dp_buffers.pcm, g_a2dp_buffers.decoded, 128u)) {
        ++g_audio_dropped;
        return 0;
    }
    g_audio_last_frame = ux_now_us();
    return 0;
}

#if STADIA_A16
static void wired_pcm(const uint8_t *p, unsigned n) {
    unsigned ch = wired_channels();
    int16_t pcm[96];
    unsigned frames = n / (2 * ch);
    if (frames > 48)
        return;
    for (unsigned i = 0; i < frames; i++)
        for (unsigned j = 0; j < ch; j++) {
            unsigned k = (i * ch + j) * 2;
            int v = (int16_t)(p[k] | (p[k + 1] << 8));
            if (j < 2)
                pcm[2 * i + j] = v;
            else {
                unsigned a = (v < 0 ? -v : v) * 100u / 32768u;
                if (a > wired_haptic[j - 2])
                    wired_haptic[j - 2] = a;
                wired_haptic_sumsq[j - 2] += a * a;
                if (j == 2)
                    wired_haptic_count++;
            }
        }
    if (audio_rumble_now_allowed())
        for (unsigned i = 0; i < frames; i++)
            audio_rumble_feed(&g_audio_rumble, pcm[2 * i], pcm[2 * i + 1]);
    wired_media_at = ux_now_us();
    if (wired_owner && g_audio_running && audio_pcm_put(&g_pcm, g_a2dp_buffers.pcm, pcm, frames))
        wired_drops++;
}
static int wired_audio_poll(void) {
    uint32_t now = ux_now_us();
    if (!wired_alt || !g_ux_timer_ready || (now - wired_media_at) > 150000u) {
        wired_release();
        return 0;
    }
    if (g_controller_profile == PROFILE_DS && audio_rumble_active)
        audio_rumble_stop(); /* audio source must not leak into DS haptics */
    if (g_controller_profile != PROFILE_DS && wired_effect_active) {
        wired_effect_active = 0;
        bt_set_haptics(0, 0); /* stale DS envelope must not block audio */
    }
    if (g_controller_profile == PROFILE_DS && now - wired_effect_at >= 8000) {
        /* Envelope, not raw peak: blend peak with RMS (a sine reads its
         * authored amplitude, noise/spikes read less than their peak),
         * gate idle dither, and decay the state between windows so
         * 8 ms gaps in the PCM do not chop the motor. The result is a
         * separate source folded under classic rumble in main.c. */
        uint8_t out[2];
        for (unsigned i = 0; i < 2; i++) {
            uint32_t rms = wired_haptic_count
                               ? rumble_isqrt32(wired_haptic_sumsq[i] / wired_haptic_count)
                               : 0u;
            uint32_t env = (wired_haptic[i] + rms * 141u / 100u) / 2u;
            if (env < 3u)
                env = 0u;
            uint32_t decayed = (uint32_t)wired_haptic_env[i] * 60u / 100u;
            if (decayed > env)
                env = decayed;
            if (env > 100u)
                env = 100u;
            wired_haptic_env[i] = (uint8_t)env;
            out[i] = (uint8_t)env;
        }
        if (out[0] || out[1] || wired_effect_active)
            bt_set_haptics(out[0], out[1]);
        wired_effect_active = !!(out[0] || out[1]);
        wired_haptic[0] = wired_haptic[1] = 0;
        wired_haptic_sumsq[0] = wired_haptic_sumsq[1] = 0;
        wired_haptic_count = 0;
        wired_effect_at = now;
    }
    if (g_controller_profile != PROFILE_DS && now - audio_rumble_at >= 8000) {
        audio_rumble_at = now;
        if (audio_rumble_now_allowed()) {
            uint8_t out[2];
            audio_rumble_window(&g_audio_rumble, out);
            if (out[0] || out[1] || audio_rumble_active)
                bt_set_haptics(out[0], out[1]);
            audio_rumble_active = !!(out[0] || out[1]);
        } else {
            audio_rumble_stop();
        }
    }
    if (g_a2dp.state == A2DP_STREAMING)
        return 0;
    if (now - wired_jack_at >= 100000u) {
        uint8_t jack = 0;
        wired_jack_at = now;
        if (lpi2c_read_reg(LPI2C1_BASE, 0x3bu, 0x0bu, &jack) || !(jack & 8u) || g_audio_fault) {
            if (wired_owner) {
                audio_hardware_stop();
                wired_owner = 0;
            }
        } else if (!wired_owner && !g_audio_running) {
            wired_owner = 1;
            if (a2dp_output_start_hardware()) {
                audio_hardware_stop();
                wired_owner = 0;
            }
        }
    }
    if (wired_owner && !g_audio_prefilled && g_pcm_write - g_pcm_read >= 2048) {
        if (audio_tone_codec_unmute(&k_a2dp_io)) {
            wired_release();
        } else {
            g_audio_prefilled = 1;
            g_audio_status = "USB_PLAYING";
        }
    }
    return 1;
}
#endif
static void a2dp_output_poll(void) {
#if STADIA_A16
    if (wired_audio_poll())
        return;
#endif
#if STADIA_JACK_AUDIO
    if (!profile_has_audio(g_controller_profile) || !g_ux_timer_ready)
        return;
    uint32_t tick = ux_now_us();
    if ((uint32_t)(tick - g_audio_jack_at) > 100000u) {
        uint8_t value = 0;
        int ok = lpi2c_read_reg(LPI2C1_BASE, 0x3bu, 0x0bu, &value) == 0;
        int change = audio_jack_step(&g_audio_jack, ok, (value & 8u) != 0u);
        g_audio_jack_at = tick;
        if (!g_audio_jack.present && g_audio_running) {
            a2dp_output_stop();
            g_audio_status = ok ? "WAITING_FOR_JACK" : "JACK_READ_FAILED";
        }
#if STADIA_JACK_ROUTE
        audio_route_poll(g_audio_jack.present, g_bt.connected, g_bt.encrypted, tick);
#endif
        if (change > 0 && g_a2dp.state == A2DP_STREAMING && !g_audio_running &&
            !g_audio_jack.fault && !g_audio_shutdown_error) {
            if (a2dp_output_start_hardware() != 0)
                g_audio_jack.fault = 1u;
        }
    }
    /* New START can occur while the jack was already confirmed present. */
    if (g_a2dp.state == A2DP_STREAMING && g_audio_jack.present && !g_audio_running &&
        !g_audio_jack.fault && !g_audio_shutdown_error && g_audio_status[0] == 'W') {
        if (a2dp_output_start_hardware() != 0)
            g_audio_jack.fault = 1u;
    }
#endif
    if (!g_audio_running)
        return;
    uint32_t now = ux_now_us();
    if (g_audio_fault || g_a2dp.stop_requested || (uint32_t)(now - g_audio_last_frame) > 3000000u) {
        g_audio_status = g_audio_fault           ? "SAI_FAULT"
                         : g_a2dp.stop_requested ? "TX_QUEUE_OVERFLOW"
                                                 : "NO_MEDIA_TIMEOUT";
#if STADIA_JACK_AUDIO
        /* Source silence isn't an output hardware fault. Resume on fresh media,
         * without a permanent fault latch or a loop of power-up attempts. */
        int hardware_fault = g_audio_fault || g_a2dp.stop_requested;
        a2dp_output_stop();
        g_audio_jack.fault = hardware_fault ? 1u : 0u;
#else
        a2dp_clear_stream();
        g_a2dp.state = A2DP_OPEN;
#endif
        return;
    }
    if (!g_audio_prefilled && g_pcm_write - g_pcm_read >= 2048u) {
        /* IRQ continues zero output during potentially blocking codec writes. */
        if (audio_tone_codec_unmute(&k_a2dp_io)) {
            g_audio_status = "UNMUTE_FAILED";
            a2dp_clear_stream();
            g_a2dp.state = A2DP_OPEN;
            return;
        }
        g_audio_prefilled = 1u;
        g_audio_status = "PLAYING";
    }
#if !STADIA_JACK_AUDIO
    if ((uint32_t)(now - g_audio_jack_at) > 100000u) {
        uint8_t jack;
        if (lpi2c_read_reg(LPI2C1_BASE, 0x3bu, 0x0bu, &jack) || !(jack & 8u)) {
            g_audio_status = "JACK_REMOVED_OR_FAILED";
            a2dp_clear_stream();
            g_a2dp.state = A2DP_OPEN;
            return;
        }
        g_audio_jack_at = now;
    }
#endif
}

static void a2dp_print_status(void) {
    usb_cdc_puts(STADIA_JACK_AUDIO ? "AUDIO A4 state=" : "AUDIO A3 state=");
    usb_cdc_put_u32(g_a2dp.state);
#if STADIA_JACK_AUDIO
    usb_cdc_puts(" jack=");
    usb_cdc_put_u32(g_audio_jack.present);
    usb_cdc_puts(" jack_fault=");
    usb_cdc_put_u32(g_audio_jack.fault);
    usb_cdc_puts(" jack_changes=");
    usb_cdc_put_u32(g_audio_jack.changes);
#if STADIA_JACK_ROUTE
    usb_cdc_puts(" route_stage=");
    usb_cdc_put_u32(g_audio_route.stage);
    usb_cdc_puts(" route_attempts=");
    usb_cdc_put_u32(g_audio_route.attempts);
    usb_cdc_puts(" route_failures=");
    usb_cdc_put_u32(g_audio_route.failures);
#endif
#endif
    usb_cdc_puts(" status=");
    usb_cdc_puts(g_audio_status);
    usb_cdc_puts(" rate=");
    usb_cdc_put_u32(g_a2dp.frequency == 0x20u ? 44100u : 48000u);
    usb_cdc_puts(" signal_cid=");
    usb_cdc_put_u32(g_a2dp.signal_cid);
    usb_cdc_puts(" media_cid=");
    usb_cdc_put_u32(g_a2dp.media_cid);
    usb_cdc_puts(" running=");
    usb_cdc_put_u32(g_audio_running);
    usb_cdc_puts(" encrypted=");
    usb_cdc_put_u32(g_bt.encrypted);
    usb_cdc_puts(" hid_ready=");
    usb_cdc_put_u32(g_bt.hid_ready);
    usb_cdc_puts(" hid_ctrl=");
    usb_cdc_put_u32(g_bt.l2cap_open[1]);
    usb_cdc_puts(" hid_intr=");
    usb_cdc_put_u32(g_bt.l2cap_open[2]);
    usb_cdc_puts(" hid_cfg=");
    usb_cdc_put_u32(g_bt.l2cap_cfg_rx[1]);
    usb_cdc_put_u32(g_bt.l2cap_cfg_tx[1]);
    usb_cdc_put_u32(g_bt.l2cap_cfg_rx[2]);
    usb_cdc_put_u32(g_bt.l2cap_cfg_tx[2]);
    usb_cdc_puts(" signals=");
    usb_cdc_put_u32(g_a2dp.signals);
    usb_cdc_puts(" packets=");
    usb_cdc_put_u32(g_a2dp.packets);
    usb_cdc_puts(" frames=");
    usb_cdc_put_u32(g_a2dp.frames);
    usb_cdc_puts(" bad=");
    usb_cdc_put_u32(g_a2dp.bad_packets);
    usb_cdc_puts(" decode_errors=");
    usb_cdc_put_u32(g_a2dp.decode_errors);
    usb_cdc_puts(" decode_status=");
    usb_cdc_put_u32(g_audio_decode_status);
    usb_cdc_puts(" failed_reg=");
    usb_cdc_put_hex8(g_audio_failed_reg);
    usb_cdc_puts(" queued=");
    usb_cdc_put_u32(g_pcm_write - g_pcm_read);
    usb_cdc_puts(" played=");
    usb_cdc_put_u32(g_audio_played);
    usb_cdc_puts(" underruns=");
    usb_cdc_put_u32(g_audio_underruns);
    usb_cdc_puts(" dropped=");
    usb_cdc_put_u32(g_audio_dropped);
    usb_cdc_puts(" fifo_errors=");
    usb_cdc_put_u32(g_audio_fifo_errors);
    usb_cdc_puts(" irq_calls=");
    usb_cdc_put_u32(g_audio_irq_calls);
    usb_cdc_puts(" live_csr=0x");
    usb_cdc_put_hex32(g_audio_hw.owned ? TONE_TCSR : 0u);
    usb_cdc_puts(" drift_corrections=");
    usb_cdc_put_u32(g_pcm.corrections);
    usb_cdc_puts(" cleanup_error=");
    usb_cdc_put_u32(g_audio_shutdown_error);
    usb_cdc_puts(" uart_overruns=");
    usb_cdc_put_u32(g_bt_uart_overruns);
    usb_cdc_puts(" ring_drops=");
    usb_cdc_put_u32(g_bt_ring_drops);
    usb_cdc_puts("\r\n");
#if STADIA_JACK_AUDIO
    usb_cdc_puts("AUDIO RX acl=");
    usb_cdc_put_u32(g_audio_rx_acl);
    usb_cdc_puts(" l2=");
    usb_cdc_put_u32(g_audio_rx_l2);
    usb_cdc_puts(" media_cid_packets=");
    usb_cdc_put_u32(g_audio_rx_media);
    usb_cdc_puts(" unrouted=");
    usb_cdc_put_u32(g_audio_rx_unrouted);
    usb_cdc_puts(" rejected=");
    usb_cdc_put_u32(g_audio_rx_rejected);
    usb_cdc_puts(" oversize=");
    usb_cdc_put_u32(g_bt_acl_oversize);
    usb_cdc_puts(" last_cid=");
    usb_cdc_put_u32(g_audio_rx_last_cid);
    usb_cdc_puts(" last_len=");
    usb_cdc_put_u32(g_audio_rx_last_length);
    usb_cdc_puts(" sig_cfg=");
    usb_cdc_put_u32(g_bt.l2cap_cfg_rx[3]);
    usb_cdc_put_u32(g_bt.l2cap_cfg_tx[3]);
    usb_cdc_puts(" media_cfg=");
    usb_cdc_put_u32(g_bt.l2cap_cfg_rx[4]);
    usb_cdc_put_u32(g_bt.l2cap_cfg_tx[4]);
    usb_cdc_puts("\r\n");
#endif
}

#pragma once
#include <stdint.h>
/* A5 bounded AVDTP sink-initiated setup. No ACL/HID disconnect. Host routing
 * and playback are OS policy; a successful stream setup does not force a player.
 */
void audio_route_connect(unsigned channel);
void audio_route_disconnect(void);
void audio_route_stop_pending(void);
int audio_route_play(void);
typedef struct {
    uint8_t stage, label, pending, peer_seid, attempted;
    uint32_t at, attempts, failures;
} audio_route_t;
static audio_route_t g_audio_route;
enum {
    ROUTE_IDLE,
    ROUTE_SIGNAL,
    ROUTE_DISCOVER,
    ROUTE_CAPS,
    ROUTE_CONFIG,
    ROUTE_OPEN,
    ROUTE_MEDIA,
    ROUTE_START,
    ROUTE_READY
};
static void audio_route_fail(void) {
    ++g_audio_route.failures;
    g_audio_route.stage = ROUTE_IDLE;
    g_audio_route.pending = 0;
    audio_route_disconnect();
}
static void audio_route_command(uint8_t signal, const uint8_t *p, uint8_t n, uint32_t now) {
    uint8_t out[20];
    g_audio_route.label = (g_audio_route.label + 0x10u) & 0xf0u;
    out[0] = g_audio_route.label;
    out[1] = signal;
    for (unsigned i = 0; i < n; ++i)
        out[i + 2] = p[i];
    g_audio_route.pending = signal;
    g_audio_route.at = now;
    a2dp_send(g_a2dp.signal_cid, out, n + 2u);
}
static void audio_route_response(const uint8_t *p, uint16_t n, uint32_t now) {
    if (n < 2 || !g_audio_route.pending || (p[0] & 0xf0u) != g_audio_route.label ||
        (p[1] & 0x3fu) != g_audio_route.pending)
        return;
    if ((p[0] & 15u) != 2u) {
        audio_route_fail();
        return;
    }
    uint8_t signal = g_audio_route.pending;
    g_audio_route.pending = 0;
    if (signal == 1u) {
        if ((n - 2u) % 2u) {
            audio_route_fail();
            return;
        }
        for (unsigned i = 2; i + 1u < n; i += 2u) {
            if (!(p[i] & 3u) && p[i] >> 2 && !(p[i + 1] & 0xf8u)) {
                g_audio_route.peer_seid = p[i] & 0xfcu;
                g_audio_route.stage = ROUTE_CAPS;
                audio_route_command(2u, &g_audio_route.peer_seid, 1, now);
                return;
            }
        }
    } else if (signal == 2u) {
        unsigned i = 2;
        uint8_t f = 0, mode = 0, lo = 0, hi = 0, transport = 0;
        while (i + 2u <= n) {
            uint8_t cat = p[i++], size = p[i++];
            if (size > n - i) {
                audio_route_fail();
                return;
            }
            if (cat == 1u && size == 0u)
                transport = 1;
            if (cat == 7u && size == 6u && p[i] == 0u && p[i + 1] == 0u &&
                (p[i + 3] & 0x15u) == 0x15u) {
                f = (p[i + 2] & 0x20u) ? 0x20u : (p[i + 2] & 0x10u);
                mode = (p[i + 2] & 1u) ? 1u : (p[i + 2] & 2u);
                lo = p[i + 4] < 2u ? 2u : p[i + 4];
                hi = p[i + 5] > 53u ? 53u : p[i + 5];
            }
            i += size;
        }
        if (i != n || !transport || !f || !mode || lo > hi) {
            audio_route_fail();
            return;
        }
        uint8_t config[] = {0, 4, 1, 0, 7, 6, 0, 0, 0, 0x15, 0, 0};
        config[0] = g_audio_route.peer_seid;
        config[8] = f | mode;
        config[10] = lo;
        config[11] = hi;
        g_a2dp.frequency = f;
        g_a2dp.mode = mode;
        g_a2dp.min_bitpool = lo;
        g_a2dp.max_bitpool = hi;
        g_audio_route.stage = ROUTE_CONFIG;
        audio_route_command(3u, config, sizeof(config), now);
        return;
    } else if (signal == 3u && n == 2u) {
        g_a2dp.state = A2DP_CONFIGURED;
        g_a2dp.configured = 1;
        g_audio_route.stage = ROUTE_OPEN;
        audio_route_command(6u, &g_audio_route.peer_seid, 1, now);
        return;
    } else if (signal == 6u && n == 2u) {
        g_a2dp.state = A2DP_OPEN;
        g_audio_route.stage = ROUTE_MEDIA;
        g_audio_route.at = now;
        audio_route_connect(4);
        return;
    } else if (signal == 7u && n == 2u) {
        g_a2dp.state = A2DP_STREAMING;
        g_a2dp.sequence_valid = 0;
        g_audio_route.stage = ROUTE_READY;
        return;
    }
    audio_route_fail();
}
static void audio_route_poll(int jack, int connected, int encrypted, uint32_t now) {
    if (!jack || !connected || !encrypted) {
        if (g_audio_route.attempted || g_a2dp.signal_cid || g_a2dp.media_cid)
            audio_route_disconnect();
        g_audio_route.stage = ROUTE_IDLE;
        g_audio_route.pending = 0;
        g_audio_route.attempted = 0;
        return;
    }
    if (g_a2dp.state == A2DP_STREAMING) {
        g_audio_route.stage = ROUTE_READY;
        g_audio_route.pending = 0;
        return;
    }
    if (!g_audio_route.attempted) {
        g_audio_route.attempted = 1;
        ++g_audio_route.attempts;
        g_audio_route.stage = ROUTE_SIGNAL;
        g_audio_route.at = now;
        if (!g_a2dp.signal_cid)
            audio_route_connect(3);
    }
    if (g_audio_route.stage == ROUTE_SIGNAL && g_a2dp.signal_cid) {
        g_audio_route.stage = ROUTE_DISCOVER;
        audio_route_command(1, 0, 0, now);
    } else if (g_audio_route.stage == ROUTE_MEDIA && g_a2dp.media_cid) {
        if (audio_route_play() != 0) {
            audio_route_fail();
            return;
        }
        g_audio_route.stage = ROUTE_START;
        audio_route_command(7, &g_audio_route.peer_seid, 1, now);
    }
    if (g_audio_route.stage != ROUTE_IDLE && g_audio_route.stage != ROUTE_READY &&
        (uint32_t)(now - g_audio_route.at) > 5000000u)
        audio_route_fail();
}

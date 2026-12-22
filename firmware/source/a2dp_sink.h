#pragma once
#include <stdint.h>
#include <stddef.h>

/* Independent minimal AVDTP 1.3 acceptor: SBC, 44.1/48k stereo/joint, 16 blocks,
 * 8 subbands, loudness, bitpool 2..53. No AVRCP, no microphone, no BLE.
 * All received lengths/state/codec choices checked before decoding or writes.
 * Host callbacks return zero only when output/decoder setup actually succeeds. */
int a2dp_output_start(void);
void a2dp_output_stop(void);
int a2dp_decode_frame(const uint8_t *p, uint16_t n);
void a2dp_send(uint16_t cid, const uint8_t *p, uint16_t n);
enum { A2DP_IDLE, A2DP_CONFIGURED, A2DP_OPEN, A2DP_STREAMING };
typedef struct {
    uint16_t signal_cid, media_cid;
    uint8_t state, min_bitpool, max_bitpool, mode, configured, frequency;
    uint8_t sequence_valid, stop_requested;
    uint16_t sequence;
    uint32_t signals, packets, frames, bad_packets, decode_errors, sequence_gaps;
} a2dp_sink_t;
static a2dp_sink_t g_a2dp;
#if STADIA_JACK_ROUTE
static int audio_route_jack_present(void);
static uint32_t audio_route_now(void);
#include "audio_route.h"
#endif

static int a2dp_one_bit(uint8_t v) {
    return v && !(v & (v - 1u));
}
static void a2dp_clear_stream(void) {
    a2dp_output_stop();
    g_a2dp.sequence_valid = 0u;
}
static void a2dp_reset(void) {
    a2dp_clear_stream();
    g_a2dp = (a2dp_sink_t){0};
#if STADIA_JACK_ROUTE
    g_audio_route = (audio_route_t){0};
#endif
}
static void a2dp_reply(uint8_t label, uint8_t signal, int accept, const uint8_t *p, uint8_t n) {
    uint8_t out[32];
    if (n > 30u || !g_a2dp.signal_cid)
        return;
    out[0] = (uint8_t)((label & 0xf0u) | (accept ? 2u : 3u));
    out[1] = signal;
    for (unsigned i = 0u; i < n; ++i)
        out[2u + i] = p[i];
    a2dp_send(g_a2dp.signal_cid, out, (uint16_t)(n + 2u));
}
static int a2dp_parse_config(const uint8_t *p, uint16_t n, uint8_t *category, uint8_t *error) {
    unsigned pos = 0u;
    uint8_t transport = 0u, codec = 0u;
    uint8_t mode = 0u, lo = 0u, hi = 0u, frequency = 0u;
    while (pos < n) {
        if (n - pos < 2u) {
            *category = 0;
            *error = 0x11;
            return 0;
        }
        uint8_t cat = p[pos++], len = p[pos++];
        *category = cat;
        if (len > n - pos) {
            *error = 0x11;
            return 0;
        }
        if (cat == 1u) {
            if (len || transport) {
                *error = 0x18;
                return 0;
            }
            transport = 1u;
        } else if (cat == 7u) {
            if (codec || len != 6u || p[pos] != 0u || p[pos + 1] != 0u) {
                *error = 0x29;
                return 0;
            }
            /* exactly one frequency/channel choice, matching advertised subset */
            uint8_t f = p[pos + 2], x = p[pos + 3];
            frequency = f & 0xf0u;
            mode = f & 15u;
            lo = p[pos + 4];
            hi = p[pos + 5];
            if ((frequency != 0x10u && frequency != 0x20u) || !a2dp_one_bit(mode) || (mode & ~3u) ||
                x != 0x15u || lo < 2u || hi > 53u || lo > hi) {
                *error = 0x29;
                return 0;
            }
            codec = 1u;
        } else {
            *error = 0x17;
            return 0;
        } /* optional services not advertised */
        pos += len;
    }
    if (!transport || !codec) {
        *category = !transport ? 1u : 7u;
        *error = 0x17;
        return 0;
    }
    g_a2dp.mode = mode;
    g_a2dp.min_bitpool = lo;
    g_a2dp.max_bitpool = hi;
    g_a2dp.frequency = frequency;
    return 1;
}

static void a2dp_signal(const uint8_t *p, uint16_t n) {
    if (n < 2u)
        return;
    uint8_t label = p[0] & 0xf0u, signal = p[1] & 0x3fu;
    if ((p[0] & 3u) != 0u) {
#if STADIA_JACK_ROUTE
        audio_route_response(p, n, audio_route_now());
#endif
        return;
    }
    ++g_a2dp.signals;
    if ((p[0] & 0x0cu) || p[1] & 0xc0u) {
        uint8_t error = 0x11;
        a2dp_reply(label, signal, 0, &error, 1);
        return;
    }
    const uint8_t *v = p + 2;
    uint16_t size = (uint16_t)(n - 2u);
    uint8_t error = 0x31, category = 0, reply[12];
#if STADIA_JACK_ROUTE
    if (!audio_route_jack_present()) {
        if (signal == 3u || signal == 7u || signal == 9u) {
            reply[0] = signal == 3u ? 0u : 4u;
            reply[1] = 0x31;
            a2dp_reply(label, signal, 0, reply, 2);
        } else
            a2dp_reply(label, signal, 0, &error, 1);
        return;
    }
    /* If the source initiates configuration, yield instead of racing two setups. */
    if (signal == 3u && g_a2dp.state == A2DP_IDLE) {
        g_audio_route.pending = 0;
        g_audio_route.stage = ROUTE_READY;
        g_audio_route.attempted = 1;
    }
#endif
    if (signal == 1u && size == 0u) { /* Discover, SEP 1 sink, audio, in-use bit */
        reply[0] = (uint8_t)(4u | (g_a2dp.state != A2DP_IDLE ? 2u : 0u));
        reply[1] = 8u;
        a2dp_reply(label, signal, 1, reply, 2);
        return;
    }
    if ((signal == 2u || signal == 12u) && size == 1u && v[0] == 4u) {
        static const uint8_t caps[] = {1, 0, 7, 6, 0, 0, 0x33, 0x15, 2, 53};
        a2dp_reply(label, signal, 1, caps, sizeof(caps));
        return;
    }
    if (signal == 3u) { /* SetConfiguration: acceptor SEID, initiator SEID, caps */
        if (size < 2u || v[0] != 4u || !(v[1] >> 2) || (v[1] & 3u)) {
            error = 0x12;
        } else if (g_a2dp.state != A2DP_IDLE) {
            error = 0x31;
        } else if (a2dp_parse_config(v + 2, (uint16_t)(size - 2u), &category, &error)) {
            g_a2dp.state = A2DP_CONFIGURED;
            g_a2dp.configured = 1u;
            a2dp_reply(label, signal, 1, 0, 0);
            return;
        }
        reply[0] = category;
        reply[1] = error;
        a2dp_reply(label, signal, 0, reply, 2);
        return;
    }
    if (signal == 4u && size == 1u && v[0] == 4u && g_a2dp.state != A2DP_IDLE) {
        uint8_t caps[] = {1,
                          0,
                          7,
                          6,
                          0,
                          0,
                          (uint8_t)(g_a2dp.frequency | g_a2dp.mode),
                          0x15,
                          g_a2dp.min_bitpool,
                          g_a2dp.max_bitpool};
        a2dp_reply(label, signal, 1, caps, sizeof(caps));
        return;
    }
    if (signal == 6u && size == 1u && v[0] == 4u && g_a2dp.state == A2DP_CONFIGURED) {
        g_a2dp.state = A2DP_OPEN;
        a2dp_reply(label, signal, 1, 0, 0);
        return;
    }
    if (signal == 7u && size == 1u && v[0] == 4u && g_a2dp.state == A2DP_STREAMING) {
        a2dp_reply(label, signal, 1, 0, 0);
        return; /* idempotent duplicate start */
    }
    if (signal == 7u && size == 1u && v[0] == 4u && g_a2dp.state == A2DP_OPEN && g_a2dp.media_cid) {
        if (a2dp_output_start() == 0) {
            g_a2dp.sequence_valid = 0u;
            g_a2dp.state = A2DP_STREAMING;
            a2dp_reply(label, signal, 1, 0, 0);
            return;
        }
        error = 0x31;
    } else if (signal == 9u && size == 1u && v[0] == 4u &&
               (g_a2dp.state == A2DP_STREAMING || g_a2dp.state == A2DP_OPEN)) {
        a2dp_clear_stream();
        g_a2dp.state = A2DP_OPEN;
        a2dp_reply(label, signal, 1, 0, 0);
        return;
    } else if ((signal == 8u || signal == 10u) && size == 1u && v[0] == 4u &&
               g_a2dp.state != A2DP_IDLE) {
        a2dp_clear_stream();
        g_a2dp.state = A2DP_IDLE;
        g_a2dp.configured = 0u;
        a2dp_reply(label, signal, 1, 0, 0);
        return;
    }
    /* START/SUSPEND reject includes failed SEID. Others carry error only. */
    if (signal == 7u || signal == 9u) {
        reply[0] = 4;
        reply[1] = error;
        a2dp_reply(label, signal, 0, reply, 2);
    } else
        a2dp_reply(label, signal, 0, &error, 1);
}

/* Strict frame pre-validation BEFORE calling the external decoder. Only the
 * negotiated stereo/joint subset is allowed, preventing nonsensical bitpools
 * from reaching the vendor decoder's release-build allocation code. */
static uint16_t a2dp_sbc_length(const uint8_t *p, uint16_t n) {
    if (n < 4u || p[0] != 0x9cu)
        return 0;
    uint8_t mode = (p[1] >> 2) & 3u;
    uint8_t format = g_a2dp.frequency == 0x20u ? 0xb1u : 0xf1u;
    if ((p[1] & 0xf3u) != format || mode < 2u || ((mode == 3u ? 1u : 2u) != g_a2dp.mode) ||
        p[2] < g_a2dp.min_bitpool || p[2] > g_a2dp.max_bitpool)
        return 0;
    return (uint16_t)(12u + ((16u * p[2] + (mode == 3u ? 8u : 0u) + 7u) / 8u));
}

static void a2dp_media(const uint8_t *p, uint16_t n) {
    if (g_a2dp.state != A2DP_STREAMING)
        return;
    ++g_a2dp.packets;
    if (n < 13u || (p[0] >> 6) != 2u)
        goto bad;
    unsigned offset = 12u + 4u * (p[0] & 15u), end = n;
    if (offset >= end)
        goto bad;
    if (p[0] & 0x20u) {
        uint8_t padding = p[n - 1];
        if (!padding || padding > end - offset)
            goto bad;
        end -= padding;
    }
    if (p[0] & 0x10u) {
        if (end - offset < 4u)
            goto bad;
        unsigned ext = 4u + 4u * (((unsigned)p[offset + 2] << 8) | p[offset + 3]);
        if (ext > end - offset)
            goto bad;
        offset += ext;
    }
    if (offset >= end)
        goto bad;
    uint8_t header = p[offset++], count = header & 15u;
    if ((header & 0xf0u) || !count)
        goto bad; /* no fragmented SBC media in A3 */
    unsigned check = offset;
    for (unsigned i = 0u; i < count; ++i) {
        uint16_t bytes = a2dp_sbc_length(p + check, (uint16_t)(end - check));
        if (!bytes || bytes > end - check)
            goto bad;
        check += bytes;
    }
    if (check != end)
        goto bad;
    uint16_t seq = ((uint16_t)p[2] << 8) | p[3];
    if (g_a2dp.sequence_valid) {
        int16_t diff = (int16_t)(seq - g_a2dp.sequence);
        if (diff <= 0)
            return; /* duplicate / stale packet */
        if (diff != 1)
            ++g_a2dp.sequence_gaps;
    }
    g_a2dp.sequence = seq;
    g_a2dp.sequence_valid = 1u;
    for (unsigned i = 0u; i < count; ++i) {
        uint16_t bytes = a2dp_sbc_length(p + offset, (uint16_t)(end - offset));
        if (a2dp_decode_frame(p + offset, bytes) != 0) {
            ++g_a2dp.decode_errors;
            return;
        }
        ++g_a2dp.frames;
        offset += bytes;
    }
    return;
bad:
    ++g_a2dp.bad_packets;
}

/* Dedicated Audio Sink SDP record, handle 10002. Caller buffers >=100 bytes. */
static uint16_t a2dp_sdp_record(uint8_t *out) {
    static const uint8_t record[] = {
        0x35, 0x44, 0x09, 0,    0,    0x0a, 0,    1,    0,    2,    0x09, 0,    1,    0x35,
        3,    0x19, 0x11, 0x0b, 0x09, 0,    4,    0x35, 0x10, 0x35, 6,    0x19, 1,    0,
        0x09, 0,    0x19, 0x35, 6,    0x19, 0,    0x19, 0x09, 1,    3,    0x09, 0,    5,
        0x35, 3,    0x19, 0x10, 2,    0x09, 0,    9,    0x35, 8,    0x35, 6,    0x19, 0x11,
        0x0d, 0x09, 1,    3,    0x09, 3,    0x11, 0x09, 0,    1};
    for (unsigned i = 0u; i < sizeof(record); ++i)
        out[i] = record[i];
    out[1] = (uint8_t)(sizeof(record) - 2u);
    return sizeof(record);
}

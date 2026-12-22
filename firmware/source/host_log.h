#pragma once
#include <stddef.h>
#include <stdint.h>

/* Host output-report log (config op 0x2C, CAP_HOST_LOG): the last host
 * packets that tried to drive the motors, so a host that never rumbles
 * (Steam) can be told apart from one whose packets we reject or accept
 * without a motor command (the web page that works). RAM only.
 *
 * Request payload: [start], the index of a record counting from the
 * oldest (0), or 0xFF to clear the log (which also restarts seq at 0).
 * Reply payload: [ver=1, total, start, count, out_lo, out_hi, bad_lo,
 * bad_hi, records...] with at most HOST_LOG_PAGE_MAX records; out/bad
 * are the wired accepted/rejected counters, truncated to 16 bits.
 * A record is 20 bytes: seq_lo, seq_hi, repeats_lo, repeats_hi,
 * transport, profile, result, len, then the first 12 packet bytes
 * (zero padded). seq grows by one per host packet, so a coalesced run
 * shows up as a seq gap of repeats-1 after its first packet; repeats
 * is the number of packets the record stands for (1 = seen once).
 * len is the packet length, capped at 255. */
enum {
    HOST_LOG_CAPACITY = 32,
    HOST_LOG_DATA = 12,
    HOST_LOG_PAGE_MAX = 2,
    HOST_LOG_HEADER_WIRE = 8,
    HOST_LOG_ENTRY_WIRE = 20,
    HOST_LOG_PAGE_WIRE = HOST_LOG_HEADER_WIRE + HOST_LOG_PAGE_MAX * HOST_LOG_ENTRY_WIRE
};
enum { HOST_LOG_USB_OUT = 0, HOST_LOG_USB_EP0 = 1, HOST_LOG_BLUETOOTH = 2 };
/* ACCEPTED means the packet was handled but carried no motor command
 * (a Switch subcommand with neutral rumble bytes, a DualSense light
 * update); the other two say what the motors were left at. */
enum {
    HOST_LOG_REJECTED = 0,
    HOST_LOG_ACCEPTED = 1,
    HOST_LOG_ACCEPTED_RUMBLE = 2,
    HOST_LOG_ACCEPTED_NO_RUMBLE = 3
};

typedef struct {
    uint16_t seq;
    uint16_t repeats;
    uint8_t transport;
    uint8_t profile; /* PROFILE_* value, Xbox for the Xbox-shaped identities */
    uint8_t result;
    uint8_t len;
    uint8_t data[HOST_LOG_DATA];
} host_log_entry_t;

static host_log_entry_t g_host_log[HOST_LOG_CAPACITY] __attribute__((unused));
static uint8_t g_host_log_head __attribute__((unused)); /* oldest record */
static uint8_t g_host_log_count __attribute__((unused));
static uint16_t g_host_log_next_seq __attribute__((unused));

/* Motor percentages after the last bt_set_rumble(). Defined here, not in
 * main.c, because the output-report handlers are included before the
 * haptics code and have to read them right after handling a packet. */
static uint8_t g_rumble_l __attribute__((unused));
static uint8_t g_rumble_r __attribute__((unused));

/* Wired host output packets accepted/rejected (the out/bad counters of
 * the 0x2C reply). Defined here so the reply does not depend on the
 * wired USB code being in the image. */
static uint32_t wired_out_count __attribute__((unused));
static uint32_t wired_bad __attribute__((unused));

static inline uint8_t host_log_result_motor(void) {
    return (g_rumble_l || g_rumble_r) ? HOST_LOG_ACCEPTED_RUMBLE : HOST_LOG_ACCEPTED_NO_RUMBLE;
}

static inline void host_log_clear(void) {
    g_host_log_head = 0;
    g_host_log_count = 0;
    g_host_log_next_seq = 0;
}

static inline unsigned host_log_total(void) {
    return g_host_log_count;
}

/* Record one host packet. A packet identical to the previous one (same
 * transport/profile/result/len and first 12 bytes) only bumps repeats,
 * so a host streaming the same rumble effect does not evict the init
 * sequence that explains it. */
static inline void host_log_add(uint8_t transport, uint8_t profile, uint8_t result,
                                const uint8_t *data, unsigned len) {
    uint16_t seq = g_host_log_next_seq++;
    uint8_t bytes[HOST_LOG_DATA] = {0};
    for (unsigned i = 0; i < HOST_LOG_DATA && i < len; i++)
        bytes[i] = data ? data[i] : 0;
    uint8_t stored_len = len > 255u ? 255u : (uint8_t)len;
    if (g_host_log_count) {
        host_log_entry_t *last =
            &g_host_log[(g_host_log_head + g_host_log_count - 1u) & (HOST_LOG_CAPACITY - 1u)];
        int same = last->transport == transport && last->profile == profile &&
                   last->result == result && last->len == stored_len;
        for (unsigned i = 0; same && i < HOST_LOG_DATA; i++)
            same = last->data[i] == bytes[i];
        if (same && last->repeats < 0xFFFFu) {
            last->repeats++;
            return;
        }
    }
    host_log_entry_t entry = {seq, 1, transport, profile, result, stored_len, {0}};
    for (unsigned i = 0; i < HOST_LOG_DATA; i++)
        entry.data[i] = bytes[i];
    if (g_host_log_count < HOST_LOG_CAPACITY) {
        g_host_log[(g_host_log_head + g_host_log_count) & (HOST_LOG_CAPACITY - 1u)] = entry;
        g_host_log_count++;
    } else {
        g_host_log[g_host_log_head] = entry;
        g_host_log_head = (uint8_t)((g_host_log_head + 1u) & (HOST_LOG_CAPACITY - 1u));
    }
}

/* Record `index` counting from the oldest, or NULL past the end. */
static inline const host_log_entry_t *host_log_entry_at(unsigned index) {
    if (index >= g_host_log_count)
        return NULL;
    return &g_host_log[(g_host_log_head + index) & (HOST_LOG_CAPACITY - 1u)];
}

/* Serialize one reply page into `payload` (HOST_LOG_PAGE_WIRE bytes);
 * returns its length. A start past the end yields count 0. */
static inline unsigned host_log_page(uint8_t start, uint32_t out_count, uint32_t bad_count,
                                     uint8_t *payload) {
    unsigned count = 0;
    if (start < g_host_log_count) {
        count = g_host_log_count - start;
        if (count > HOST_LOG_PAGE_MAX)
            count = HOST_LOG_PAGE_MAX;
    }
    payload[0] = 1;
    payload[1] = g_host_log_count;
    payload[2] = start;
    payload[3] = (uint8_t)count;
    payload[4] = (uint8_t)out_count;
    payload[5] = (uint8_t)(out_count >> 8);
    payload[6] = (uint8_t)bad_count;
    payload[7] = (uint8_t)(bad_count >> 8);
    for (unsigned i = 0; i < count; i++) {
        const host_log_entry_t *entry = host_log_entry_at(start + i);
        uint8_t *r = payload + HOST_LOG_HEADER_WIRE + i * HOST_LOG_ENTRY_WIRE;
        r[0] = (uint8_t)entry->seq;
        r[1] = (uint8_t)(entry->seq >> 8);
        r[2] = (uint8_t)entry->repeats;
        r[3] = (uint8_t)(entry->repeats >> 8);
        r[4] = entry->transport;
        r[5] = entry->profile;
        r[6] = entry->result;
        r[7] = entry->len;
        for (unsigned j = 0; j < HOST_LOG_DATA; j++)
            r[8 + j] = entry->data[j];
    }
    return HOST_LOG_HEADER_WIRE + count * HOST_LOG_ENTRY_WIRE;
}

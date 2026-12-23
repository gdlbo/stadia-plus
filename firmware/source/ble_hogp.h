#pragma once
#include <stdint.h>
#include <stddef.h>
#include "host_log.h"
#include "ble_crypto.h"
#include "stadia_hid_descriptor.h"
#if STADIA_BLE_STOCK_REPORT
#include "ble_stock_report.h"
#define BLE_REPORT_MAP k_ble_stock_report_map
#else
#define BLE_REPORT_MAP k_stadia_hid_desc
#endif

void ble_send(uint16_t cid, const uint8_t *p, uint16_t n);
void ble_command(uint16_t opcode, const uint8_t *p, uint8_t n);
uint32_t ble_clock(void);
uint8_t ble_battery(void);
/* Defined in controller_profile.h, which this header does not include;
 * declared here so standalone includers (host tests) see it. */
static void profile_bt_rumble_reset(void);
enum {
    BLE_SMP_IDLE,
    BLE_SMP_RANDOM,
    BLE_SMP_CONFIRM,
    BLE_SMP_PEER_RANDOM,
    BLE_SMP_ENCRYPT,
    BLE_SMP_KEY_REPLY,
#if STADIA_BLE_SC
    BLE_SMP_SC,
#endif
    BLE_SMP_BONDED
};
typedef struct {
    uint8_t valid, type, peer[6], ltk[16], rand[8];
    uint16_t ediv, cccd;
    uint8_t sc;
} ble_bond_t;
#if STADIA_XBOX_BLE
#include "xbox_hid_descriptor.h"
static struct {
    ble_bond_t bonds[4];
    uint8_t next, valid, type, peer[6];
} ble_store[2];
#define g_ble_bonds (ble_store[g_xbox_ble].bonds)
#define g_ble_bond_next (ble_store[g_xbox_ble].next)
#define g_ble_last_valid (ble_store[g_xbox_ble].valid)
#define g_ble_last_type (ble_store[g_xbox_ble].type)
#define g_ble_last_peer (ble_store[g_xbox_ble].peer)
#define BLE_MAP_LEN (g_xbox_ble ? sizeof(k_xbox_hid_desc) : sizeof(BLE_REPORT_MAP))
#define BLE_MAP_MAX sizeof(k_xbox_hid_desc)
#else
static ble_bond_t g_ble_bonds[4];
static uint8_t g_ble_bond_next, g_ble_last_valid, g_ble_last_type, g_ble_last_peer[6];
#define BLE_MAP_LEN sizeof(BLE_REPORT_MAP)
#define BLE_MAP_MAX 256
#endif
typedef struct {
    uint8_t connected, encrypted, type, peer[6], own[6], smp, random_count;
    uint8_t req[7], rsp[7], random[40], confirm[16], stk[16];
    uint16_t handle, mtu, cccd_input, cccd_battery, cccd_changed;
    uint8_t battery_notified; /* last notified percent, 0xFF = none yet */
    uint8_t protocol, suspended, report[16], output[8];
    uint32_t pairing_at, att_requests, notifications, pair_failures, rx_errors;
    uint8_t last_pair_reason, last_peer_reason, peer_auth, security_requested;
    uint8_t secure_connection;
#if STADIA_A20
    uint8_t cfg_retained_bond; /* 0 none, 1 selected, 2 encryption confirmed */
#endif
} ble_hogp_t;
static ble_hogp_t g_ble;
/* Set from the BLE/ATT path when the bond store changes; the main loop
 * persists it with nvm_save() (flash writes are not safe in that context). */
static volatile uint8_t g_ble_bond_dirty;
static volatile uint8_t g_ble_cfg_cmd[64];
static volatile uint8_t g_ble_cfg_pending;
static volatile uint8_t g_ble_cfg_cccd;
static uint8_t g_ble_cfg_rx[64];
static uint8_t g_ble_cfg_rx_len;
static uint16_t g_ble_att_max = 64;
static uint16_t g_ble_hci_bytes __attribute__((unused)) = 27;
static void ble_put16(uint8_t *p, uint16_t v) {
    p[0] = (uint8_t)v;
    p[1] = (uint8_t)(v >> 8);
}
static uint16_t ble_u16(const uint8_t *p) {
    return (uint16_t)p[0] | ((uint16_t)p[1] << 8);
}
static void ble_copy(uint8_t *d, const uint8_t *s, unsigned n) {
    for (unsigned i = 0; i < n; ++i)
        d[i] = s[i];
}
static void ble_pair_fail(uint8_t reason);
#if STADIA_BLE_SC
#include "ble_sc.h"
#endif
static void ble_link_reset(const uint8_t own[6]) {
    profile_bt_rumble_reset();
#if STADIA_BLE_SC
    ble_sc_abort();
#endif
    uint8_t address[6];
    ble_copy(address, own, 6);
    g_ble = (ble_hogp_t){.mtu = 23, .protocol = 1, .battery_notified = 0xff};
    ble_copy(g_ble.own, address, 6);
    g_ble.report[0] = 8;
    for (unsigned i = 3; i < 7; ++i)
        g_ble.report[i] = 128;
#if STADIA_XBOX_BLE
    if (g_xbox_ble) {
        const pro_input_t neutral = {.lx = 2048, .ly = 2048, .rx = 2048, .ry = 2048};
        uint8_t r[17];
        profile_xbox_bt_input(&neutral, r);
        ble_copy(g_ble.report, r + 1, 16);
    }
#endif
}
static void ble_pair_fail(uint8_t reason) {
#if STADIA_A20
    g_ble.cfg_retained_bond = 0u;
#endif
#if STADIA_BLE_SC
    ble_sc_abort();
#endif
    uint8_t p[] = {5, reason};
    ble_send(6, p, 2);
    ++g_ble.pair_failures;
    g_ble.last_pair_reason = reason;
    g_ble.smp = BLE_SMP_IDLE;
    for (unsigned i = 0; i < 40; ++i)
        g_ble.random[i] = 0;
    for (unsigned i = 0; i < 16; ++i) {
        g_ble.stk[i] = 0;
        g_ble.confirm[i] = 0;
    }
}
static void ble_smp(const uint8_t *p, uint16_t n) {
    if (!n)
        return;
    if (p[0] == 1 && n == 7) {
        if (g_ble.smp != BLE_SMP_IDLE && g_ble.smp != BLE_SMP_BONDED) {
            ble_pair_fail(8);
            return;
        }
        /* Dedicated host slot: an occupied slot never re-pairs in place.
         * The user resets the slot explicitly (Stadia+Y) first, so a
         * second host cannot silently take over the slot's bond. */
        {
            uint8_t host_slot = host_current_slot();
            int occupied = host_slot && g_ble_bonds[host_slot].valid;
            int peer_bonded = occupied && !g_ble_bonds[host_slot].sc &&
                              g_ble_bonds[host_slot].type == g_ble.type &&
                              ble_equal(g_ble_bonds[host_slot].peer, g_ble.peer, 6);
            if (!host_slot_ble_pairing_allowed(host_slot, occupied, peer_bonded)) {
                ble_pair_fail(5); /* Pairing Not Supported */
                return;
            }
        }
        /* Hosts can propose LinkKey/CTKD (bit3) alongside normal LE keys.
         * A8 does not implement CTKD/SC; negotiate unsupported bits OFF instead
         * of rejecting an otherwise valid request solely for proposing them.
         * Reserved bits, non-128-bit key, OOB and authenticated-only policies
         * are not silently accepted. The response never claims SC or MITM. */
        if (p[1] > 4 || p[2] || p[4] != 16 || p[5] & ~15u || p[6] & ~15u || (p[3] & 0xc0u) ||
            (p[3] & 3u) > 1u) {
            ble_pair_fail(6);
            return;
        }
        g_ble.peer_auth = p[3];
#if STADIA_BLE_SC
        if (g_sc.busy || g_sc.initializing) {
            ble_pair_fail(8);
            return;
        }
        ble_sc_abort();
#endif
        ble_copy(g_ble.req, p, 7);
        /* LE Legacy Just Works, 128-bit, no OOB/SC/CTKD/MITM claimed. */
        uint8_t response[] = {2, 3, 0, (uint8_t)(p[3] & 1u), 16, 0, (uint8_t)(p[6] & 1u)};
#if STADIA_BLE_SC
        if ((p[3] & 8u) && g_sc.available) {
            response[3] |= 8u;
            response[5] = response[6] = 0;
            g_sc.negotiated = 1;
        }
#endif
        if ((p[3] & 1u) && !response[6]
#if STADIA_BLE_SC
            && !g_sc.negotiated
#endif
        ) {
            ble_pair_fail(3);
            return;
        }
        ble_copy(g_ble.rsp, response, 7);
        g_ble.smp = BLE_SMP_RANDOM;
        g_ble.random_count = 0;
        g_ble.pairing_at = ble_clock();
        ble_command(0x2018, 0, 0);
        return; /* cryptographic RNG from radio, not GPT */
    }
#if STADIA_BLE_SC
    if (ble_sc_smp(p, n))
        return;
#endif
    if (p[0] == 3 && n == 17 && g_ble.smp == BLE_SMP_CONFIRM) {
        ble_copy(g_ble.confirm, p + 1, 16);
        uint8_t out[17] = {3};
        ble_c1(g_ble.random, g_ble.req, g_ble.rsp, g_ble.type, g_ble.peer, g_ble.own, out + 1);
        g_ble.smp = BLE_SMP_PEER_RANDOM;
        ble_send(6, out, 17);
        return;
    }
    if (p[0] == 4 && n == 17 && g_ble.smp == BLE_SMP_PEER_RANDOM) {
        uint8_t confirm[16];
        ble_c1(p + 1, g_ble.req, g_ble.rsp, g_ble.type, g_ble.peer, g_ble.own, confirm);
        if (!ble_equal(confirm, g_ble.confirm, 16)) {
            ble_pair_fail(4);
            return;
        }
        ble_s1(g_ble.random, p + 1, g_ble.stk);
        uint8_t out[17] = {4};
        ble_copy(out + 1, g_ble.random, 16);
        g_ble.smp = BLE_SMP_ENCRYPT;
        ble_send(6, out, 17);
        return;
    }
    if (p[0] == 5 && n == 2) {
#if STADIA_BLE_SC
        ble_sc_abort();
#endif
        g_ble.last_peer_reason = p[1];
        g_ble.smp = BLE_SMP_IDLE;
        for (unsigned i = 0; i < 40u; ++i)
            g_ble.random[i] = 0;
        for (unsigned i = 0; i < 16u; ++i) {
            g_ble.stk[i] = 0;
            g_ble.confirm[i] = 0;
        }
        return;
    }
    ble_pair_fail(8);
}
static void ble_random_complete(const uint8_t *e, unsigned n) {
    if (g_ble.smp != BLE_SMP_RANDOM)
        return;
    if (n != 14 || e[0] != 0x0e || e[3] != 0x18 || e[4] != 0x20 || e[5] != 0) {
        ble_pair_fail(8);
        return;
    }
    if (g_ble.random_count >= 5) {
        ble_pair_fail(8);
        return;
    }
    ble_copy(g_ble.random + g_ble.random_count * 8u, e + 6, 8);
    ++g_ble.random_count;
    if (g_ble.random_count < 5)
        ble_command(0x2018, 0, 0);
    else {
#if STADIA_BLE_SC
        if (g_sc.negotiated) {
            ble_sc_random_ready();
            return;
        }
#endif
        g_ble.smp = BLE_SMP_CONFIRM;
        ble_send(6, g_ble.rsp, 7);
    }
}
static void ble_ltk_request(const uint8_t rand[8], uint16_t ediv) {
#if STADIA_A20
    g_ble.cfg_retained_bond = 0u;
#endif
    uint8_t out[18];
    ble_put16(out, g_ble.handle);
    uint8_t zero[8] = {0};
    if (g_ble.smp == BLE_SMP_ENCRYPT && ediv == 0 && ble_equal(rand, zero, 8)) {
        ble_copy(out + 2, g_ble.stk, 16);
        g_ble.smp = BLE_SMP_KEY_REPLY;
        ble_command(0x201a, out, 18);
        return;
    }
#if STADIA_BLE_SC
    if (g_ble.smp != BLE_SMP_IDLE && g_ble.smp != BLE_SMP_BONDED) {
        /* A retained old bond must not bypass this pairing's DHKey checks. */
        ble_command(0x201b, out, 2);
        return;
    }
#endif
    for (unsigned i = 0; i < 4; ++i) {
        if (!host_slot_entry_visible(host_current_slot(), i,
                                        g_host_dedicated_ble[g_xbox_ble ? 1u : 0u]))
            continue;
        ble_bond_t *b = &g_ble_bonds[i];
        /* SC bonds use EDIV=0/RAND=0 and the central may rotate its RPA, so
         * match SC by the LTK slot, not by the peer address. The selected
         * host slot is what disambiguates several SC bonds: each slot has
         * its own identity address, so only its host auto-reconnects here.
         * Legacy bonds keep the address match. */
        int addr_ok = b->sc || (b->type == g_ble.type && ble_equal(b->peer, g_ble.peer, 6));
        if (b->valid && addr_ok && b->ediv == ediv && ble_equal(b->rand, rand, 8)) {
#if STADIA_A20
            g_ble.cfg_retained_bond = 1u;
#endif
            ble_copy(out + 2, b->ltk, 16);
            g_ble.smp = BLE_SMP_BONDED;
            g_ble.secure_connection = b->sc;
            ble_command(0x201a, out, 18);
            return;
        }
    }
    ble_command(0x201b, out, 2);
}
static void ble_encryption(int enabled) {
    g_ble.encrypted = enabled ? 1 : 0;
#if STADIA_A20
    if (!enabled)
        g_ble.cfg_retained_bond = 0u;
    else if (g_ble.cfg_retained_bond == 1u)
        g_ble.cfg_retained_bond = 2u;
#endif
    if (!enabled) {
        g_ble.cccd_input = g_ble.cccd_battery = 0;
        g_ble.battery_notified = 0xff;
#if STADIA_BLE_SC
        g_ble.secure_connection = 0;
        ble_sc_abort();
        g_ble.smp = BLE_SMP_IDLE;
        sc_wipe(g_ble.random, sizeof(g_ble.random));
        sc_wipe(g_ble.stk, sizeof(g_ble.stk));
        sc_wipe(g_ble.confirm, sizeof(g_ble.confirm));
#endif
        return;
    }
    if (g_ble.smp == BLE_SMP_KEY_REPLY) {
#if STADIA_BLE_SC
        if (g_sc.negotiated && g_sc.stage == SC_WAIT_ENCRYPT)
            ble_sc_bond();
        else
#endif
            if (g_ble.rsp[6] & 1u) {
            uint8_t out[17] = {6};
            ble_copy(out + 1, g_ble.random + 16, 16);
            ble_send(6, out, 17);
            out[0] = 7;
            ble_put16(out + 1, ble_u16(g_ble.random + 32));
            ble_copy(out + 3, g_ble.random + 32, 8);
            ble_send(6, out, 11);
            unsigned slot = host_current_slot();
            if (slot) {
                /* Dedicated slot: write only its own entry. */
                g_host_dedicated_ble[g_xbox_ble ? 1u : 0u] |= (uint8_t)(1u << slot);
            } else {
                /* Legacy slot: same peer keeps its entry, then first
                 * free, then round-robin eviction that never touches a
                 * dedicated slot's bond. */
                slot = HOST_SLOTS;
                for (unsigned i = 0; i < 4; ++i)
                    if (!(g_host_dedicated_ble[g_xbox_ble ? 1u : 0u] & (uint8_t)(1u << i)) &&
                        g_ble_bonds[i].valid && g_ble_bonds[i].type == g_ble.type &&
                        ble_equal(g_ble_bonds[i].peer, g_ble.peer, 6)) {
                        slot = i;
                        break;
                    }
                if (slot == HOST_SLOTS)
                    for (unsigned i = 0; i < 4; ++i)
                        if (!g_ble_bonds[i].valid) {
                            slot = i;
                            break;
                        }
                if (slot == HOST_SLOTS)
                    slot = host_slot_evict_index(
                        &g_ble_bond_next, g_host_dedicated_ble[g_xbox_ble ? 1u : 0u]);
            }
            ble_bond_t *b = &g_ble_bonds[slot];
            *b = (ble_bond_t){.valid = 1, .type = g_ble.type};
            ble_copy(b->peer, g_ble.peer, 6);
            ble_copy(b->ltk, g_ble.random + 16, 16);
            ble_copy(b->rand, g_ble.random + 32, 8);
            b->ediv = ble_u16(g_ble.random + 32);
            g_ble_last_valid = 1;
            g_ble_last_type = g_ble.type;
            ble_copy(g_ble_last_peer, g_ble.peer, 6);
            g_ble_bond_dirty = 1u;
        }
        g_ble.smp = BLE_SMP_BONDED;
    }
    int cccd_restored = 0;
    for (unsigned i = 0; i < 4; ++i)
        if (host_slot_entry_visible(host_current_slot(), i,
                                        g_host_dedicated_ble[g_xbox_ble ? 1u : 0u]) && g_ble_bonds[i].valid &&
            g_ble_bonds[i].type == g_ble.type &&
            ble_equal(g_ble_bonds[i].peer, g_ble.peer, 6)) {
            g_ble.cccd_input = g_ble_bonds[i].cccd;
            cccd_restored = 1;
        }
    if (!cccd_restored)
        for (unsigned i = 0; i < 4; ++i)
            if (host_slot_entry_visible(host_current_slot(), i,
                                        g_host_dedicated_ble[g_xbox_ble ? 1u : 0u]) && g_ble_bonds[i].valid &&
                g_ble_bonds[i].sc) {
                g_ble.cccd_input = g_ble_bonds[i].cccd;
                break;
            }
    for (unsigned i = 0; i < 40; ++i)
        g_ble.random[i] = 0;
    for (unsigned i = 0; i < 16; ++i) {
        g_ble.stk[i] = 0;
        g_ble.confirm[i] = 0;
    }
}
static void ble_clear_peer(void) {
    const uint8_t *peer = g_ble.connected ? g_ble.peer : g_ble_last_peer;
    uint8_t type = g_ble.connected ? g_ble.type : g_ble_last_type;
    uint8_t host_slot = host_current_slot();
    if (!host_slot && !g_ble.connected && !g_ble_last_valid)
        return;
    if (host_slot) {
        /* Explicit reset of a dedicated slot clears exactly its entry,
         * even when disconnected (the peer may be an unresolvable RPA). */
        g_ble_bonds[host_slot] = (ble_bond_t){0};
        g_host_dedicated_ble[g_xbox_ble ? 1u : 0u] &= (uint8_t)~(1u << host_slot);
        g_ble_last_valid = 0;
    } else {
        for (unsigned i = 0; i < 4; ++i)
            if (!(g_host_dedicated_ble[g_xbox_ble ? 1u : 0u] & (uint8_t)(1u << i)) &&
                g_ble_bonds[i].valid && g_ble_bonds[i].type == type &&
                ble_equal(g_ble_bonds[i].peer, peer, 6))
                g_ble_bonds[i] = (ble_bond_t){0};
        if (g_ble_last_valid && g_ble_last_type == type && ble_equal(g_ble_last_peer, peer, 6))
            g_ble_last_valid = 0;
    }
    g_ble_bond_dirty = 1u;
}

/* ATT database. Handles are stable for this separate experimental BLE identity.
 * Characteristic declaration read values are built from the following value.
 * Only SIG services: GAP/GATT/Device Information/Battery/HID. */
typedef struct {
    uint16_t uuid;
    uint8_t properties, secure;
} ble_attr_t;
static const ble_attr_t k_ble_attrs[] = {
    {0, 0, 0},
    {0x2800, 0, 0},
    {0x2803, 2, 0},
    {0x2a00, 2, 0},
    {0x2803, 2, 0},
    {0x2a01, 2, 0},
    /* Peripheral Preferred Connection Parameters: without it centrals
     * pick their own (often 30-50 ms) interval and only our L2CAP update
     * request could fix it after input was already enabled. */
    {0x2803, 2, 0},
    {0x2a04, 2, 0},
    {0x2800, 0, 0},
    {0x2803, 0x20, 0},
    {0x2a05, 0x20, 0},
    {0x2902, 0, 1},
    {0x2800, 0, 0},
    {0x2803, 2, 0},
    {0x2a50, 2, 0},
    {0x2800, 0, 0},
    {0x2803, 0x12, 0},
    {0x2a19, 0x12, 0},
    {0x2902, 0, 1},
    {0x2800, 0, 0},
    {0x2803, 2, 0},
    {0x2a4a, 2, 0},
    {0x2803, 2, 0},
    {0x2a4b, 2, 0},
    {0x2803, 0x12, 0},
    {0x2a4d, 0x12, 1},
    {0x2902, 0, 1},
    {0x2908, 0, 0},
#if STADIA_BLE_STOCK_REPORT
    {0x2803, 0x0a, 0},
    {0x2a4d, 0x0a, 1},
    {0x2908, 0, 0}, /* observed stock output Read+Write */
#else
    {0x2803, 0x0e, 0},
    {0x2a4d, 0x0e, 1},
    {0x2908, 0, 0},
#endif
    {0x2803, 0x06, 0},
    {0x2a4e, 0x06, 1},
    {0x2803, 4, 0},
    {0x2a4c, 4, 1},
    /* vendor settings service: 0xFF10, write 0xFF11, notify 0xFF12 */
    {0x2800, 0, 0},
    {0x2803, 0x08, 0},
    {0xff11, 0x08, 1},
    {0x2803, 0x10, 0},
    {0xff12, 0x10, 1},
    {0x2902, 0, 0},
    /* Second Device Information instance appended at the end so the
     * handles above stay put for bonded hosts: manufacturer, model,
     * serial, firmware revision. */
    {0x2800, 0, 0},
    {0x2803, 2, 0},
    {0x2a29, 2, 0},
    {0x2803, 2, 0},
    {0x2a24, 2, 0},
    {0x2803, 2, 0},
    {0x2a25, 2, 0},
    {0x2803, 2, 0},
    {0x2a26, 2, 0}};
#define BLE_LAST_HANDLE ((uint16_t)(sizeof(k_ble_attrs) / sizeof(k_ble_attrs[0]) - 1u))
static uint16_t ble_service_end(uint16_t h) {
    for (uint16_t i = h + 1; i <= BLE_LAST_HANDLE; ++i)
        if (k_ble_attrs[i].uuid == 0x2800)
            return i - 1;
    return BLE_LAST_HANDLE;
}
static uint16_t ble_attr_value(uint16_t h, uint8_t *out) {
    if (!h || h > BLE_LAST_HANDLE)
        return 0;
    uint16_t uuid = k_ble_attrs[h].uuid;
    if (uuid == 0x2800) {
        uint16_t service = h == 1    ? 0x1800
                           : h == 8  ? 0x1801
                           : h == 12 ? 0x180a
                           : h == 41 ? 0x180a
                           : h == 15 ? 0x180f
                           : h == 35 ? 0xff10
                                     : 0x1812;
        ble_put16(out, service);
        return 2;
    }
    if (uuid == 0x2803) {
        out[0] = (g_xbox_ble && h == 28) ? 0x0e : k_ble_attrs[h].properties;
        ble_put16(out + 1, h + 1);
        ble_put16(out + 3, k_ble_attrs[h + 1].uuid);
        return 5;
    }
    if (h == 3) {
        const char *name = g_xbox_ble ? "Xbox Wireless Controller" : "Stadia BLE";
        unsigned i = 0;
        while (name[i]) {
            out[i] = (uint8_t)name[i];
            ++i;
        }
        return i;
    }
    if (h == 5) {
        ble_put16(out, 0x03c4);
        return 2;
    } /* Gamepad appearance */
    if (h == 7) {
        /* PPCP: interval 6..9 (7.5..11.25 ms), slave latency 0,
         * supervision timeout 200 (2 s). Latency 0: a gamepad must not
         * skip connection events, the saved power is not worth a missed
         * or late input report. */
        ble_put16(out, 6);
        ble_put16(out + 2, 9);
        ble_put16(out + 4, 0);
        ble_put16(out + 6, 200);
        return 8;
    }
    if (h == 10) {
        ble_put16(out, 1);
        ble_put16(out + 2, BLE_LAST_HANDLE);
        return 4;
    }
    if (h == 14) {
        out[0] = 2;
        ble_put16(out + 1, g_xbox_ble ? 0x045e : 0x18d1);
        ble_put16(out + 3, g_xbox_ble ? 0x0b13 : 0x9400);
        /* PnP ID product version. Xbox identity: BCD 99.99, above every
         * real Xbox release (5.23.6), so hosts never offer a firmware
         * update for the emulated pad. Stadia identity: BCD 1.00, what
         * Google's final Bluetooth firmware (bruce 337784) reports.
         * Keep in sync with PROFILE_REPORTED_FW_BCD /
         * STADIA_REPORTED_FW_BCD in controller_profile.h, which this
         * header does not include. */
        ble_put16(out + 5, g_xbox_ble ? 0x9999 : 0x0100);
        return 7;
    }
    if (h == 17) {
        out[0] = ble_battery();
        return 1;
    }
    if (h == 21) {
        const uint8_t info[] = {0x11, 1, 0, 2};
        ble_copy(out, info, 4);
        return 4;
    }
    if (h == 23) {
#if STADIA_XBOX_BLE
        if (g_xbox_ble) {
            ble_copy(out, k_xbox_hid_desc, sizeof(k_xbox_hid_desc));
            return sizeof(k_xbox_hid_desc);
        }
#endif
        ble_copy(out, BLE_REPORT_MAP, sizeof(BLE_REPORT_MAP));
        return sizeof(BLE_REPORT_MAP);
    }
    if (h == 25) {
        unsigned n = g_xbox_ble ? 16 : 10;
        ble_copy(out, g_ble.report, n);
        return n;
    }
    if (h == 29) {
        unsigned n = g_xbox_ble ? 8 : 4;
        ble_copy(out, g_ble.output, n);
        return n;
    }
    if (h == 27 || h == 30) {
        out[0] = h == 27 ? (g_xbox_ble ? 1 : 3) : (g_xbox_ble ? 3 : 5);
        out[1] = h == 27 ? 1 : 2;
        return 2;
    }
    if (h == 32) {
        out[0] = g_ble.protocol;
        return 1;
    }
    if (h == 34) {
        out[0] = g_ble.suspended;
        return 1;
    }
    if (h == 43 || h == 45 || h == 49) {
        /* Same identity split as the PnP ID above. */
        const char *s = h == 43   ? (g_xbox_ble ? "Microsoft" : "Google")
                        : h == 45 ? (g_xbox_ble ? "Xbox Wireless Controller" : "Stadia Controller")
                                  : (g_xbox_ble ? "99.99" : "1.00");
        unsigned i = 0;
        while (s[i]) {
            out[i] = (uint8_t)s[i];
            ++i;
        }
        return i;
    }
    if (h == 47) {
        static const char hx[] = "0123456789ABCDEF";
        for (unsigned i = 0; i < 6u; ++i) {
            uint8_t v = g_ble.own[5u - i];
            out[2u * i] = (uint8_t)hx[v >> 4];
            out[2u * i + 1u] = (uint8_t)hx[v & 15u];
        }
        return 12;
    }
    if (uuid == 0x2902) {
        ble_put16(out, h == 11   ? g_ble.cccd_changed
                       : h == 18 ? g_ble.cccd_battery
                       : h == 40 ? (uint16_t)g_ble_cfg_cccd
                                 : g_ble.cccd_input);
        return 2;
    }
    return 0;
}
/* Notify the vendor config reply (handle 39, ATT opcode 0x1B). */
static void ble_cfg_notify(const uint8_t *data, unsigned len) {
    if (!g_ble.connected || !g_ble_cfg_cccd)
        return;
    unsigned max = g_ble.mtu > 3 ? g_ble.mtu - 3u : 20u;
    uint8_t out[64 + 3];
    unsigned off = 0;
    while (off < len) {
        unsigned n = len - off;
        if (n > max)
            n = max;
        out[0] = 0x1b;
        out[1] = (uint8_t)(39 & 0xff);
        out[2] = (uint8_t)(39 >> 8);
        ble_copy(out + 3, data + off, n);
        ble_send(4, out, (uint16_t)(n + 3));
        off += n;
    }
}
static void ble_att_error(uint8_t opcode, uint16_t handle, uint8_t error) {
    uint8_t out[] = {1, opcode, (uint8_t)handle, (uint8_t)(handle >> 8), error};
    ble_send(4, out, 5);
}
/* No heap, max ATT MTU 64. Lengths checked before every field. */
static void ble_att(const uint8_t *p, uint16_t n) {
    if (!n)
        return;
    ++g_ble.att_requests;
    uint8_t op = p[0], out[64], value[BLE_MAP_MAX];
    uint16_t h = 0;
    if (op == 2 && n == 3) {
        uint16_t mtu = ble_u16(p + 1);
        if (mtu < 23) {
            ble_att_error(op, 0, 4);
            return;
        }
        g_ble.mtu = mtu > g_ble_att_max ? g_ble_att_max : mtu;
        out[0] = 3;
        ble_put16(out + 1, g_ble_att_max);
        ble_send(4, out, 3);
        return;
    }
    if (op == 6 && n >= 7) { /* Find By Type Value: primary service UUID16 */
        uint16_t start = ble_u16(p + 1), end = ble_u16(p + 3), type = ble_u16(p + 5);
        unsigned used = 1;
        if (!start || start > end) {
            ble_att_error(op, start, 1);
            return;
        }
        if (type != 0x2800 || n != 9) {
            ble_att_error(op, start, 0x0a);
            return;
        }
        out[0] = 7;
        for (h = start; h <= end && h <= BLE_LAST_HANDLE; ++h)
            if (k_ble_attrs[h].uuid == type) {
                unsigned size = ble_attr_value(h, value);
                if (size == 2 && ble_equal(value, p + 7, 2) && used + 4u <= g_ble.mtu) {
                    ble_put16(out + used, h);
                    ble_put16(out + used + 2, ble_service_end(h));
                    used += 4;
                }
            }
        if (used == 1) {
            ble_att_error(op, start, 0x0a);
            return;
        }
        ble_send(4, out, used);
        return;
    }
    if ((op == 4 || op == 8 || op == 0x10) && n >= 5) {
        uint16_t start = ble_u16(p + 1), end = ble_u16(p + 3);
        if (!start || start > end) {
            ble_att_error(op, start, 1);
            return;
        }
        if (op == 4 && n != 5) {
            ble_att_error(op, start, 4);
            return;
        }
        if (op != 4 && n != 7) {
            ble_att_error(op, start, 0x10);
            return;
        }
        uint16_t type = op == 4 ? 0 : ble_u16(p + 5);
        unsigned used = 2, entry = 0;
        out[0] = op + 1;
        out[1] = op == 4 ? 1 : 0;
        if (op == 0x10 && type != 0x2800) {
            ble_att_error(op, start, 0x10);
            return;
        }
        for (h = start; h <= end && h <= BLE_LAST_HANDLE; ++h) {
            if (type && k_ble_attrs[h].uuid != type)
                continue;
            if (k_ble_attrs[h].secure && !g_ble.encrypted && op != 4 && type != 0x2902 &&
                type != 0x2908) {
                if (used == 2) {
                    ble_att_error(op, h, 0x0f);
                    return;
                }
                break;
            }
            unsigned size;
            if (op == 4) {
                ble_put16(value, k_ble_attrs[h].uuid);
                size = 2;
            } else
                size = ble_attr_value(h, value);
            unsigned item = size + (op == 0x10 ? 4u : 2u);
            if (!entry) {
                entry = item;
                if (op != 4)
                    out[1] = (uint8_t)item;
            }
            if (item != entry || used + item > g_ble.mtu)
                break;
            ble_put16(out + used, h);
            used += 2;
            if (op == 0x10) {
                ble_put16(out + used, ble_service_end(h));
                used += 2;
            }
            ble_copy(out + used, value, size);
            used += size;
        }
        if (used == 2) {
            ble_att_error(op, start, 0x0a);
            return;
        }
        ble_send(4, out, (uint16_t)used);
        return;
    }
    if ((op == 0x0a && n == 3) || (op == 0x0c && n == 5)) {
        h = ble_u16(p + 1);
        unsigned offset = op == 0x0c ? ble_u16(p + 3) : 0;
        if (!h || h > BLE_LAST_HANDLE) {
            ble_att_error(op, h, 1);
            return;
        }
        if (k_ble_attrs[h].secure && !g_ble.encrypted) {
            ble_att_error(op, h, 0x0f);
            return;
        }
        if (h == 34) {
            ble_att_error(op, h, 2);
            return;
        }
        unsigned size = ble_attr_value(h, value);
        if (offset > size) {
            ble_att_error(op, h, 7);
            return;
        }
        size -= offset;
        if (size > g_ble.mtu - 1u)
            size = g_ble.mtu - 1u;
        out[0] = op + 1;
        ble_copy(out + 1, value + offset, size);
        ble_send(4, out, size + 1);
        return;
    }
    if ((op == 0x12 || op == 0x52) && n >= 3) {
        h = ble_u16(p + 1);
        uint8_t error = 0;
        if (!h || h > BLE_LAST_HANDLE)
            error = 1;
        /* Vendor settings service: usable without bonding (HID stays encrypted). */
        else if (h == 40) {
            uint16_t c = n == 5 ? ble_u16(p + 3) : 0xffff;
            if (c != 0u && c != 1u)
                error = 0x13;
            else
                g_ble_cfg_cccd = (uint8_t)c;
        } else if (h == 37) {
            unsigned len = n >= 3 ? n - 3 : 0;
            for (unsigned i = 0; i < len && g_ble_cfg_rx_len < 64; ++i)
                g_ble_cfg_rx[g_ble_cfg_rx_len++] = p[3 + i];
            if (g_ble_cfg_rx_len >= 64) {
                g_ble_cfg_rx_len = 0;
                for (unsigned i = 0; i < 64; ++i)
                    g_ble_cfg_cmd[i] = g_ble_cfg_rx[i];
                g_ble_cfg_pending = 1;
            }
        } else if (!g_ble.encrypted)
            error = 0x0f;
        else if (h == 11 || h == 18 || h == 26) {
            uint16_t c = n == 5 ? ble_u16(p + 3) : 0xffff;
            if (c != 0u && c != (h == 11 ? 2u : 1u))
                error = 0x13;
            else if (h == 11)
                g_ble.cccd_changed = c;
            else if (h == 18) {
                g_ble.cccd_battery = c;
                if (c == 1u)
                    g_ble.battery_notified = 0xff; /* initial notify from ble_poll */
            }
            else {
                g_ble.cccd_input = c;
                int stored = 0;
                for (unsigned i = 0; i < 4; ++i)
                    if (host_slot_entry_visible(host_current_slot(), i,
                                        g_host_dedicated_ble[g_xbox_ble ? 1u : 0u]) && g_ble_bonds[i].valid &&
                        g_ble_bonds[i].type == g_ble.type &&
                        ble_equal(g_ble_bonds[i].peer, g_ble.peer, 6)) {
                        g_ble_bonds[i].cccd = c;
                        stored = 1;
                    }
                if (!stored)
                    for (unsigned i = 0; i < 4; ++i)
                        if (host_slot_entry_visible(host_current_slot(), i,
                                        g_host_dedicated_ble[g_xbox_ble ? 1u : 0u]) &&
                            g_ble_bonds[i].valid && g_ble_bonds[i].sc) {
                            g_ble_bonds[i].cccd = c;
                            break;
                        }
            }
        } else if (h == 32 || h == 34) {
            if (n != 4 || p[3] > 1)
                error = 0x13;
            else if (h == 32) {
                if (p[3] != 1)
                    error = 0x13;
                else
                    g_ble.protocol = 1;
            } else {
                g_ble.suspended = p[3] == 0 ? 1 : 0;
                if (g_ble.suspended)
                    bt_set_rumble(0, 0);
            }
        } else if (h == 29) {
            /* Output report value as received (no report ID on BLE);
             * log profiles are PROFILE_XBOX / PROFILE_STADIA_BLE. */
            unsigned value_len = n >= 3 ? n - 3 : 0;
#if STADIA_XBOX_BLE
            if (g_xbox_ble) {
                if (n != 11) {
                    error = 0x0d;
                    host_log_add(HOST_LOG_BLUETOOTH, 1, HOST_LOG_REJECTED, p + 3, value_len);
                } else {
                    uint8_t r[9] = {3}, l = 0, v = 0;
                    ble_copy(r + 1, p + 3, 8);
                    ble_copy(g_ble.output, p + 3, 8);
                    int valid = profile_bt_rumble(r, 9, &l, &v);
                    if (valid && !g_ble.suspended)
                        bt_set_rumble(l, v);
                    host_log_add(HOST_LOG_BLUETOOTH, 1,
                                 !valid ? HOST_LOG_REJECTED
                                 : g_ble.suspended ? HOST_LOG_ACCEPTED
                                                   : host_log_result_motor(),
                                 p + 3, value_len);
                }
            } else
#endif
                if (n != 7) {
                error = 0x0d;
                host_log_add(HOST_LOG_BLUETOOTH, 3, HOST_LOG_REJECTED, p + 3, value_len);
            } else {
                uint8_t report[5] = {5}, left = 0, right = 0;
                ble_copy(report + 1, p + 3, 4);
                ble_copy(g_ble.output, p + 3, 4);
                int valid = profile_stadia_rumble(report, 5, &left, &right);
                if (valid && !g_ble.suspended)
                    bt_set_rumble(left, right);
                host_log_add(HOST_LOG_BLUETOOTH, 3,
                             !valid ? HOST_LOG_REJECTED
                             : g_ble.suspended ? HOST_LOG_ACCEPTED
                                               : host_log_result_motor(),
                             p + 3, value_len);
            }
        } else
            error = 3;
        if (op == 0x52)
            return;
        if (error) {
            ble_att_error(op, h, error);
            return;
        }
        out[0] = 0x13;
        ble_send(4, out, 1);
        return;
    }
    if (op == 0x1e && n == 1)
        return;
    if (!(op & 0x40u))
        ble_att_error(op, 0, 6);
}
static void ble_input(const pro_input_t *in) {
#if STADIA_XBOX_BLE
    if (g_xbox_ble) {
        uint8_t r[17];
        profile_xbox_bt_input(in, r);
        ble_copy(g_ble.report, r + 1, 16);
    } else
#endif
#if STADIA_BLE_STOCK_REPORT
        ble_stock_input(in, g_ble.report);
#else
    uint8_t report[11];
    profile_stadia_input(in, report);
    ble_copy(g_ble.report, report + 1, 10);
#endif
    if (!g_ble.connected || !g_ble.encrypted || g_ble.cccd_input != 1 || g_ble.suspended)
        return;
    uint8_t out[19] = {0x1b, 25, 0};
    unsigned n = g_xbox_ble ? 16 : 10;
    ble_copy(out + 3, g_ble.report, n);
    ble_send(4, out, n + 3);
    ++g_ble.notifications;
}
static void ble_poll(void) {
#if STADIA_BLE_SC
    if (g_sc.initializing && (uint32_t)(ble_clock() - g_sc.initialized_at) > 10000000u) {
        g_sc.initializing = 0;
        g_sc.last_status = 0xff;
        g_sc.available = 0;
        uint8_t on = 1;
        ble_command(0x200a, &on, 1);
    }
#endif
    if (g_ble.smp > BLE_SMP_IDLE && g_ble.smp < BLE_SMP_BONDED &&
        (uint32_t)(ble_clock() - g_ble.pairing_at) > 30000000u)
        ble_pair_fail(8);
    /* Battery Level notifications (handle 17): the characteristic declared
     * notify and hosts subscribe, but nothing was ever sent, so SDL/host
     * battery stayed at whatever the first read returned for the whole
     * session. Send on subscribe and whenever the percent changes. */
    if (g_ble.connected && g_ble.encrypted && g_ble.cccd_battery == 1u) {
        uint8_t level = ble_battery();
        if (level != g_ble.battery_notified) {
            uint8_t out[4] = {0x1b, 17, 0, level};
            ble_send(4, out, sizeof(out));
            g_ble.battery_notified = level;
        }
    }
    /* The GATT database gained the PPCP characteristic, shifting every
     * handle after it: tell bonded centrals with a Service Changed
     * indication (once per connection, after they enable it) so cached
     * handle tables are rediscovered instead of silently wrong. */
    static uint8_t changed_sent;
    if (!g_ble.connected)
        changed_sent = 0;
    else if (!changed_sent && g_ble.encrypted && g_ble.cccd_changed == 2) {
        uint8_t ind[7] = {0x1d, 10, 0, 1, 0, (uint8_t)BLE_LAST_HANDLE,
                          (uint8_t)(BLE_LAST_HANDLE >> 8)};
        ble_send(4, ind, sizeof(ind));
        changed_sent = 1;
    }
    /* Ask the central for a short connection interval once input reports are
     * enabled: hosts otherwise often keep 30-50 ms, which caps the input rate.
     * 7.5-11.25 ms, slave latency 0 (never skip a connection event; the
     * old latency 4 could delay input by up to 4 intervals), 2 s
     * supervision timeout. Matches the PPCP characteristic. A refusal is
     * harmless. */
    static uint8_t param_requested, param_id;
    if (!g_ble.connected)
        param_requested = 0;
    else if (!param_requested && g_ble.encrypted && g_ble.cccd_input == 1) {
        uint8_t s[12] = {
            0x12, (uint8_t)(++param_id ? param_id : ++param_id), 8, 0, 6, 0, 9, 0, 0, 0, 200, 0};
        ble_send(5, s, 12);
        param_requested = 1;
    }
}
static void ble_adv_data(uint8_t adv[32]) {
    const uint8_t data[] = {2, 1,   6,   3,   3,   0x12, 0x18, 3,   0x19, 0xc4, 3,  11,
                            9, 'S', 't', 'a', 'd', 'i',  'a',  ' ', 'B',  'L',  'E'};
    for (unsigned i = 0; i < 32; ++i)
        adv[i] = 0;
    adv[0] = sizeof(data);
    ble_copy(adv + 1, data, sizeof(data));
    if (g_xbox_ble) {
        const char name[] = "Xbox Wireless";
        adv[12] = sizeof(name);
        adv[13] = 8;
        ble_copy(adv + 14, (const uint8_t *)name, sizeof(name) - 1);
        adv[0] = 13 + sizeof(name) - 1;
    }
}

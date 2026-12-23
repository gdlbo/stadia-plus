#pragma once
#include "ble_sc_crypto.h"
enum { SC_OFF, SC_WAIT_PUBLIC, SC_WAIT_DH, SC_WAIT_NA, SC_WAIT_EA, SC_WAIT_ENCRYPT, SC_DONE };
typedef struct {
    uint8_t public_key[64], peer_key[64], dh[32], na[16], mac[16], ltk[16];
    uint8_t available, initializing, busy, stage, negotiated, peer_key_seen, last_status;
    uint32_t initialized_at;
} ble_sc_t;
static ble_sc_t g_sc;
static const uint8_t k_sc_debug_x[] = {
    0xe6, 0x9d, 0x35, 0x0e, 0x48, 0x01, 0x03, 0xcc, 0xdb, 0xfd, 0xf4, 0xac, 0x11, 0x91, 0xf4, 0xef,
    0xb9, 0xa5, 0xf9, 0xe9, 0xa7, 0x83, 0x2c, 0x5e, 0x2c, 0xbe, 0x97, 0xf2, 0xd2, 0x03, 0xb0, 0x20};
static void ble_sc_abort(void) {
    sc_wipe(g_sc.peer_key, 64);
    sc_wipe(g_sc.dh, 32);
    sc_wipe(g_sc.na, 16);
    sc_wipe(g_sc.mac, 16);
    sc_wipe(g_sc.ltk, 16);
    g_sc.stage = SC_OFF;
    g_sc.negotiated = 0;
    g_sc.peer_key_seen = 0;
    /* busy persists until the controller returns the old DHKey completion. */
}
static void ble_sc_boot(void) {
    sc_wipe(&g_sc, sizeof(g_sc));
    g_sc.initializing = 1;
    g_sc.initialized_at = ble_clock();
    ble_command(0x2025, 0, 0); /* LE Read Local P-256 Public Key, async */
}
static void ble_sc_ready_to_confirm(void) {
    uint8_t confirm[17] = {3};
    sc_f4(g_sc.public_key, g_sc.peer_key, g_ble.random, 0, confirm + 1);
    g_sc.stage = SC_WAIT_NA;
    ble_send(6, confirm, 17);
}
static void ble_sc_meta(const uint8_t *p, unsigned n) {
    if (n < 2)
        return;
    if (p[0] == 8u && g_sc.initializing) {
        g_sc.initializing = 0;
        g_sc.last_status = p[1];
        if (n == 66u && p[1] == 0u) {
            uint8_t any = 0;
            for (unsigned i = 0; i < 64; ++i)
                any |= p[i + 2];
            if (any && !ble_equal(p + 2, k_sc_debug_x, 32)) {
                ble_copy(g_sc.public_key, p + 2, 64);
                g_sc.available = 1;
            } else
                g_sc.last_status = 0xfe; /* local invalid/debug key, do not offer SC */
        } else if (p[1] == 0u)
            g_sc.last_status = 0xfe;
        uint8_t on = 1;
        ble_command(0x200a, &on, 1);
        return;
    }
    if (p[0] == 9u && g_sc.busy) {
        g_sc.busy = 0;
        g_sc.last_status = p[1];
        if (!g_ble.connected || g_sc.stage != SC_WAIT_DH)
            return; /* stale after disconnect/failure */
        if (n != 34u || p[1] != 0u) {
            ble_pair_fail(0x0a);
            return;
        }
        uint8_t any = 0;
        for (unsigned i = 0; i < 32; ++i)
            any |= p[i + 2];
        if (!any) {
            ble_pair_fail(0x0a);
            return;
        }
        ble_copy(g_sc.dh, p + 2, 32);
        ble_sc_ready_to_confirm();
    }
}
static void ble_sc_command_status(uint16_t opcode, uint8_t status) {
    if (opcode == 0x2025 && g_sc.initializing && status) {
        g_sc.initializing = 0;
        g_sc.last_status = status;
        g_sc.available = 0;
        uint8_t on = 1;
        ble_command(0x200a, &on, 1);
    }
    if (opcode == 0x2026 && g_sc.busy && status) {
        g_sc.busy = 0;
        g_sc.last_status = status;
        if (g_sc.stage == SC_WAIT_DH)
            ble_pair_fail(0x0a);
    }
}
static void ble_sc_random_ready(void) {
    g_sc.stage = SC_WAIT_PUBLIC;
    g_ble.smp = BLE_SMP_SC;
    ble_send(6, g_ble.rsp, 7);
}
static int ble_sc_smp(const uint8_t *p, uint16_t n) {
    if (!g_sc.negotiated)
        return 0;
    if (p[0] == 0x0c && n == 65u && g_sc.stage == SC_WAIT_PUBLIC && !g_sc.busy) {
        /* Reject reflection, zero and standard debug public key. The controller
         * validates the remote P-256 point for Generate DHKey; invalid curves
         * must produce a failed command/completion, never a zero/fixed secret.
         */
        uint8_t any = 0;
        for (unsigned i = 1; i < n; ++i)
            any |= p[i];
        if (!any || ble_equal(p + 1, g_sc.public_key, 64) || ble_equal(p + 1, k_sc_debug_x, 32)) {
            ble_pair_fail(0x0a);
            return 1;
        }
        ble_copy(g_sc.peer_key, p + 1, 64);
        g_sc.peer_key_seen = 1;
        uint8_t out[65] = {0x0c};
        ble_copy(out + 1, g_sc.public_key, 64);
        ble_send(6, out, 65);
        g_sc.stage = SC_WAIT_DH;
        g_sc.busy = 1;
        ble_command(0x2026, g_sc.peer_key, 64);
        return 1;
    }
    if (p[0] == 4 && n == 17u && g_sc.stage == SC_WAIT_NA) {
        ble_copy(g_sc.na, p + 1, 16);
        uint8_t a1[7], a2[7], out[17] = {4};
        sc_address(a1, g_ble.type, g_ble.peer);
        sc_address(a2, 0, g_ble.own);
        sc_f5(g_sc.dh, g_sc.na, g_ble.random, a1, a2, g_sc.mac, g_sc.ltk);
        ble_copy(out + 1, g_ble.random, 16);
        g_sc.stage = SC_WAIT_EA;
        ble_send(6, out, 17);
        return 1;
    }
    if (p[0] == 0x0d && n == 17u && g_sc.stage == SC_WAIT_EA) {
        uint8_t a1[7], a2[7], io_a[] = {g_ble.req[3], g_ble.req[2], g_ble.req[1]};
        uint8_t io_b[] = {g_ble.rsp[3], g_ble.rsp[2], g_ble.rsp[1]}, expected[16];
        sc_address(a1, g_ble.type, g_ble.peer);
        sc_address(a2, 0, g_ble.own);
        sc_f6(g_sc.mac, g_sc.na, g_ble.random, io_a, a1, a2, expected);
        if (!ble_equal(expected, p + 1, 16)) {
            sc_wipe(expected, 16);
            ble_pair_fail(0x0b);
            return 1;
        }
        uint8_t out[17] = {0x0d};
        sc_f6(g_sc.mac, g_ble.random, g_sc.na, io_b, a2, a1, out + 1);
        g_sc.stage = SC_WAIT_ENCRYPT;
        ble_copy(g_ble.stk, g_sc.ltk, 16);
        g_ble.smp = BLE_SMP_ENCRYPT;
        ble_send(6, out, 17);
        sc_wipe(expected, 16);
        sc_wipe(g_sc.dh, 32);
        sc_wipe(g_sc.mac, 16);
        return 1;
    }
    if (p[0] == 5 && n == 2)
        return 0;
    ble_pair_fail(8);
    return 1;
}
static void ble_sc_bond(void) {
    if (g_ble.req[3] & 1u) {
        /* One SC LTK per host slot. The host rotates its RPA, so an SC
         * bond cannot be matched by peer address; the selected slot
         * (with its own identity address) is the disambiguator, and
         * ble_ltk_request only answers from the visible entry. Other
         * slots' SC bonds are never evicted here. In the legacy slot
         * this keeps the old single-SC-bond behaviour at entry 0. */
        unsigned host_slot = host_current_slot();
        if (host_slot)
            g_host_dedicated_ble[g_xbox_ble ? 1u : 0u] |= (uint8_t)(1u << host_slot);
        ble_bond_t *b = &g_ble_bonds[host_slot];
        *b = (ble_bond_t){.valid = 1, .type = g_ble.type, .sc = 1};
        ble_copy(b->peer, g_ble.peer, 6);
        ble_copy(b->ltk, g_sc.ltk, 16);
        if (!host_slot)
            g_ble_bond_next = 1u;
        g_ble_last_valid = 1;
        g_ble_last_type = g_ble.type;
        ble_copy(g_ble_last_peer, g_ble.peer, 6);
        g_ble_bond_dirty = 1u;
#if STADIA_A20
        /* Encryption is already enabled when this callback runs. Mark the
         * session as authorized so A20 live settings and SAVE work after SC
         * pairing, including when the host uses a rotating private address. */
        g_ble.cfg_retained_bond = 2u;
#endif
    }
    g_ble.secure_connection = 1;
    g_sc.stage = SC_DONE;
    sc_wipe(g_sc.peer_key, 64);
    sc_wipe(g_sc.dh, 32);
    sc_wipe(g_sc.na, 16);
    sc_wipe(g_sc.mac, 16);
    sc_wipe(g_sc.ltk, 16);
}

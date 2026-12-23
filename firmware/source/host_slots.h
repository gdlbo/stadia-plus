#pragma once
#include <stdint.h>
#include <stddef.h>

/* Multi-host slots (spike, not hardware-verified).
 *
 * Four host slots per radio identity context. A context is one Classic
 * profile (Switch / Stadia Classic / DualSense; the Xbox token and the
 * Stadia BLE profile have no Classic store in use) or one BLE identity
 * (Stadia BLE / Xbox BLE). Slot 1 is the legacy slot: same BD_ADDR as
 * before this change and the same shared 4-entry key/bond store, so an
 * existing pairing keeps working untouched. Slots 2-4 each get their own
 * BD_ADDR (profile address with the slot XORed in) and own exactly one
 * entry of that same 4-entry store -- entry index == slot index.
 *
 * A per-slot identity is what makes this work without BLE identity
 * resolution: a bonded host recognises its own slot's address and
 * auto-reconnects to it, and the firmware knows which slot's LTK/link key
 * to answer with because the user selected the slot. The alternative --
 * one identity, several Secure Connections bonds distinguished by the
 * peer -- needs the peer's IRK/identity address from SMP key
 * distribution, which this stack does not negotiate today (see
 * ble_hogp.h: key distribution is EncKey only, SC bonds are matched
 * address-agnostically because the central rotates its RPA).
 *
 * Safety rules encoded here and at the call sites:
 * - Pairing into slots 2-4 writes only that slot's entry. Pairing in
 *   slot 1 keeps the legacy first-free/round-robin behaviour but never
 *   evicts an entry marked dedicated (paired under a slot 2-4 identity).
 * - An occupied slot 2-4 rejects new pairing / unknown Classic peers
 *   until the user explicitly resets that slot (Stadia+Y). A legacy
 *   bond that happens to sit in entry 1..3 therefore shows as an
 *   occupied slot and is stranded there, never silently overwritten;
 *   it still works in slot 1, where the identity matches.
 * - Selection and per-slot last-peer live in their own versioned NVM
 *   tail record (HOST1). An old or corrupt record reads as slot 1
 *   everywhere and does not touch keys, bonds or any other record.
 */
enum {
    HOST_SLOTS = 4,
    HOST_CLASSIC_CONTEXTS = 5, /* fixed, independent of PROFILE_COUNT */
    HOST_BLE_CONTEXTS = 2,
    HOST_SLOT_RECORD_MAGIC = 0x31545348, /* "HST1" */
    HOST_SLOT_RECORD_VERSION = 1
};

/* Selected slot per context, 0-based. Zero = legacy slot 1. */
static uint8_t g_host_slot_classic[HOST_CLASSIC_CONTEXTS];
static uint8_t g_host_slot_ble[HOST_BLE_CONTEXTS];
/* Entries paired under a slot 2-4 identity, per context, bit per slot.
 * Slot 1 pairing must never evict these. */
static uint8_t g_host_dedicated_classic[HOST_CLASSIC_CONTEXTS];
static uint8_t g_host_dedicated_ble[HOST_BLE_CONTEXTS];
/* Last peer per dedicated slot (slots 2-4; slot 1 uses the legacy
 * last-peer fields). Classic peers are public BD_ADDRs. BLE peers may be
 * a rotating RPA: the value is only a reconnect hint / reset target,
 * never an identity proof. */
static uint8_t g_host_last_classic_valid[HOST_CLASSIC_CONTEXTS][HOST_SLOTS - 1];
static uint8_t g_host_last_classic[HOST_CLASSIC_CONTEXTS][HOST_SLOTS - 1][6];
static uint8_t g_host_last_ble_valid[HOST_BLE_CONTEXTS][HOST_SLOTS - 1];
static uint8_t g_host_last_ble_type[HOST_BLE_CONTEXTS][HOST_SLOTS - 1];
static uint8_t g_host_last_ble[HOST_BLE_CONTEXTS][HOST_SLOTS - 1][6];

static uint8_t host_slot_clamp(uint8_t slot) {
    return slot < HOST_SLOTS ? slot : 0u;
}
static uint8_t host_slot_step(uint8_t slot, int direction) {
    int next = (int)host_slot_clamp(slot) + (direction < 0 ? -1 : 1);
    if (next < 0)
        next = HOST_SLOTS - 1;
    if (next >= HOST_SLOTS)
        next = 0;
    return (uint8_t)next;
}
/* Store entry visibility: a dedicated slot sees only its own entry.
 * Slot 1 sees the legacy store but never a dedicated slot's entry --
 * answering an LTK/link-key request from another slot's bond would
 * both break encryption and wrongly authorize that host. */
static int host_slot_entry_visible(uint8_t slot, unsigned index, uint8_t dedicated_mask) {
    if (index == slot)
        return 1;
    return slot == 0u && !(dedicated_mask & (uint8_t)(1u << index));
}
/* Classic connection request in a dedicated slot: only the slot's own
 * peer, or anyone while the slot is empty (pairing). */
static int host_slot_classic_accept(uint8_t slot, int occupied, int peer_matches) {
    return slot == 0u || !occupied || peer_matches;
}
/* BLE pairing request in a dedicated slot: only while empty, or from
 * the already-bonded peer (legacy address match). An SC bond cannot
 * prove the peer by address, so re-pairing an occupied SC slot needs
 * an explicit reset first. */
static int host_slot_ble_pairing_allowed(uint8_t slot, int occupied, int peer_bonded) {
    return slot == 0u || !occupied || peer_bonded;
}
/* Round-robin eviction candidate for slot 1 pairing: first entry at or
 * after `next` that is not dedicated. Entry 0 is never dedicated, so
 * this always finds one. Returns the entry and advances *next past it. */
static unsigned host_slot_evict_index(uint8_t *next, uint8_t dedicated_mask) {
    for (unsigned i = 0; i < HOST_SLOTS; i++) {
        unsigned index = ((unsigned)*next + i) & (HOST_SLOTS - 1u);
        if (!(dedicated_mask & (uint8_t)(1u << index))) {
            *next = (uint8_t)(index + 1u);
            return index;
        }
    }
    return 0u; /* unreachable: bit 0 is never set in a valid mask */
}
/* Per-slot BD_ADDR: slot 1 is the profile address unchanged. Slots 2-4
 * XOR the slot into byte 1 (wire order, LSB first); the profile masks
 * already use every bit of byte 2, and the OUI bytes stay put so the
 * address remains a public address. Same collision class as the
 * existing per-profile masks: another pad's factory address could in
 * principle coincide, which only matters if both are in range. */
static void host_slot_identity(uint8_t addr[6], uint8_t slot) {
    if (slot < HOST_SLOTS)
        addr[1] ^= (uint8_t)(slot << 4);
}

/* Assistant + D-pad Left/Right cycles the slot (Up/Down is LED
 * brightness). One step per direction press, direction masked from the
 * game report until released, even if Assistant is released first --
 * the same contract as led_chord_step. */
typedef struct {
    uint8_t latched;           /* Assistant held with a direction seen */
    uint8_t direction_latched; /* one step per press */
    uint8_t masked_directions; /* btn_left bits: Right 4, Left 8 */
} host_slot_chord_t;
static int host_slot_chord_step(host_slot_chord_t *state, int assistant, int left, int right,
                                int blocked) {
    if (!assistant)
        state->latched = 0u;
    uint8_t pressed = (uint8_t)((right ? 4u : 0u) | (left ? 8u : 0u));
    state->masked_directions &= pressed;
    if (!pressed)
        state->direction_latched = 0u;
    if (!assistant || !pressed || blocked)
        return 0;
    state->latched = 1u;
    state->masked_directions |= pressed;
    if (state->direction_latched)
        return 0;
    state->direction_latched = 1u;
    if (right && !left)
        return 1;
    if (left && !right)
        return -1;
    return 0;
}

/* Slot LED: white pulses = slot number, then a steady amber tail while
 * the slot is occupied (empty slots end after the pulses). */
typedef struct {
    uint32_t shown_at;
    uint8_t slot, occupied, active;
} host_slot_led_t;
static void host_slot_led_show(host_slot_led_t *state, uint32_t now, uint8_t slot, int occupied) {
    state->shown_at = now;
    state->slot = host_slot_clamp(slot);
    state->occupied = occupied ? 1u : 0u;
    state->active = 1u;
}
static int host_slot_led_step(host_slot_led_t *state, uint32_t now, uint8_t *orange,
                              uint8_t *white) {
    *orange = *white = 0u;
    if (!state->active)
        return 0;
    uint32_t elapsed = now - state->shown_at;
    uint32_t pulses = (uint32_t)state->slot + 1u;
    if (elapsed < 120000u)
        return 1; /* dark gap first, so pulses read as blinks */
    uint32_t phase = elapsed - 120000u;
    if (phase < pulses * 360000u) {
        if ((phase % 360000u) < 180000u)
            *white = 255u;
        return 1;
    }
    if (state->occupied && phase < pulses * 360000u + 600000u) {
        *orange = 255u;
        return 1;
    }
    state->active = 0u;
    return 0;
}

/* NVM tail record. Fixed layout, own CRC; appended after the macro
 * record so older blobs read it as erased flash. */
typedef struct {
    uint32_t magic;
    uint8_t version;
    uint8_t classic_sel[HOST_CLASSIC_CONTEXTS];
    uint8_t ble_sel[HOST_BLE_CONTEXTS];
    uint8_t dedicated_classic[HOST_CLASSIC_CONTEXTS];
    uint8_t dedicated_ble[HOST_BLE_CONTEXTS];
    uint8_t last_classic_valid[HOST_CLASSIC_CONTEXTS][HOST_SLOTS - 1];
    uint8_t last_classic[HOST_CLASSIC_CONTEXTS][HOST_SLOTS - 1][6];
    uint8_t last_ble_valid[HOST_BLE_CONTEXTS][HOST_SLOTS - 1];
    uint8_t last_ble_type[HOST_BLE_CONTEXTS][HOST_SLOTS - 1];
    uint8_t last_ble[HOST_BLE_CONTEXTS][HOST_SLOTS - 1][6];
    uint8_t pad[3];
    uint32_t crc; /* CRC32 of every byte before this field */
} host_slot_record_t;

static uint32_t host_slot_crc32(const uint8_t *p, uint32_t len) {
    uint32_t crc = 0xFFFFFFFFu;
    for (uint32_t i = 0u; i < len; ++i) {
        crc ^= p[i];
        for (uint32_t bit = 0u; bit < 8u; ++bit)
            crc = (crc >> 1) ^ (0xEDB88320u & (0u - (crc & 1u)));
    }
    return ~crc;
}
static void host_slot_record_capture(host_slot_record_t *r) {
    for (unsigned i = 0; i < sizeof(*r); i++)
        ((uint8_t *)r)[i] = 0u;
    r->magic = HOST_SLOT_RECORD_MAGIC;
    r->version = HOST_SLOT_RECORD_VERSION;
    for (unsigned i = 0; i < HOST_CLASSIC_CONTEXTS; i++) {
        r->classic_sel[i] = host_slot_clamp(g_host_slot_classic[i]);
        r->dedicated_classic[i] = (uint8_t)(g_host_dedicated_classic[i] & 0x0Eu);
        for (unsigned s = 0; s < HOST_SLOTS - 1; s++) {
            r->last_classic_valid[i][s] = g_host_last_classic_valid[i][s] ? 1u : 0u;
            for (unsigned b = 0; b < 6; b++)
                r->last_classic[i][s][b] = g_host_last_classic[i][s][b];
        }
    }
    for (unsigned i = 0; i < HOST_BLE_CONTEXTS; i++) {
        r->ble_sel[i] = host_slot_clamp(g_host_slot_ble[i]);
        r->dedicated_ble[i] = (uint8_t)(g_host_dedicated_ble[i] & 0x0Eu);
        for (unsigned s = 0; s < HOST_SLOTS - 1; s++) {
            r->last_ble_valid[i][s] = g_host_last_ble_valid[i][s] ? 1u : 0u;
            r->last_ble_type[i][s] = g_host_last_ble_type[i][s] ? 1u : 0u;
            for (unsigned b = 0; b < 6; b++)
                r->last_ble[i][s][b] = g_host_last_ble[i][s][b];
        }
    }
    r->crc = host_slot_crc32((const uint8_t *)r, (uint32_t)offsetof(host_slot_record_t, crc));
}
/* Returns 1 when the record was applied. Anything else -- erased tail
 * from an older blob, bad CRC, out-of-range fields -- leaves the
 * slot 1 defaults in place and touches nothing else. */
static int host_slot_record_apply(const host_slot_record_t *r) {
    for (unsigned i = 0; i < HOST_CLASSIC_CONTEXTS; i++) {
        g_host_slot_classic[i] = 0u;
        g_host_dedicated_classic[i] = 0u;
        for (unsigned s = 0; s < HOST_SLOTS - 1; s++) {
            g_host_last_classic_valid[i][s] = 0u;
            for (unsigned b = 0; b < 6; b++)
                g_host_last_classic[i][s][b] = 0u;
        }
    }
    for (unsigned i = 0; i < HOST_BLE_CONTEXTS; i++) {
        g_host_slot_ble[i] = 0u;
        g_host_dedicated_ble[i] = 0u;
        for (unsigned s = 0; s < HOST_SLOTS - 1; s++) {
            g_host_last_ble_valid[i][s] = 0u;
            g_host_last_ble_type[i][s] = 0u;
            for (unsigned b = 0; b < 6; b++)
                g_host_last_ble[i][s][b] = 0u;
        }
    }
    if (r->magic != HOST_SLOT_RECORD_MAGIC || r->version != HOST_SLOT_RECORD_VERSION)
        return 0;
    if (r->crc != host_slot_crc32((const uint8_t *)r, (uint32_t)offsetof(host_slot_record_t, crc)))
        return 0;
    for (unsigned i = 0; i < HOST_CLASSIC_CONTEXTS; i++) {
        if (r->classic_sel[i] >= HOST_SLOTS || (r->dedicated_classic[i] & ~0x0Eu))
            return 0;
        for (unsigned s = 0; s < HOST_SLOTS - 1; s++)
            if (r->last_classic_valid[i][s] > 1u)
                return 0;
    }
    for (unsigned i = 0; i < HOST_BLE_CONTEXTS; i++) {
        if (r->ble_sel[i] >= HOST_SLOTS || (r->dedicated_ble[i] & ~0x0Eu))
            return 0;
        for (unsigned s = 0; s < HOST_SLOTS - 1; s++)
            if (r->last_ble_valid[i][s] > 1u || r->last_ble_type[i][s] > 1u)
                return 0;
    }
    for (unsigned i = 0; i < HOST_CLASSIC_CONTEXTS; i++) {
        g_host_slot_classic[i] = r->classic_sel[i];
        g_host_dedicated_classic[i] = r->dedicated_classic[i];
        for (unsigned s = 0; s < HOST_SLOTS - 1; s++) {
            g_host_last_classic_valid[i][s] = r->last_classic_valid[i][s];
            for (unsigned b = 0; b < 6; b++)
                g_host_last_classic[i][s][b] = r->last_classic[i][s][b];
        }
    }
    for (unsigned i = 0; i < HOST_BLE_CONTEXTS; i++) {
        g_host_slot_ble[i] = r->ble_sel[i];
        g_host_dedicated_ble[i] = r->dedicated_ble[i];
        for (unsigned s = 0; s < HOST_SLOTS - 1; s++) {
            g_host_last_ble_valid[i][s] = r->last_ble_valid[i][s];
            g_host_last_ble_type[i][s] = r->last_ble_type[i][s];
            for (unsigned b = 0; b < 6; b++)
                g_host_last_ble[i][s][b] = r->last_ble[i][s][b];
        }
    }
    return 1;
}

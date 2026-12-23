/* Host tests for multi-host slot policy: identity derivation, entry
 * visibility, pairing/accept gates, slot-1 eviction protection, the
 * Assistant+Left/Right chord, the slot LED timeline and the HOST1 NVM
 * record (round-trip, erased old-blob tail, corruption). */
#include <assert.h>
#include <stdint.h>
#include <string.h>
#include "host_slots.h"

static void identity(void) {
    uint8_t base[6] = {0x11, 0x22, 0x33, 0x44, 0x55, 0x66};
    uint8_t addr[6];
    memcpy(addr, base, 6);
    host_slot_identity(addr, 0);
    assert(!memcmp(addr, base, 6)); /* slot 1: legacy address unchanged */
    uint8_t seen[HOST_SLOTS][6];
    for (uint8_t slot = 0; slot < HOST_SLOTS; slot++) {
        memcpy(seen[slot], base, 6);
        host_slot_identity(seen[slot], slot);
        /* Only byte 1 changes; OUI and profile-mask byte stay put. */
        assert(seen[slot][0] == base[0] && seen[slot][2] == base[2]);
        assert(seen[slot][3] == base[3] && seen[slot][4] == base[4] && seen[slot][5] == base[5]);
        for (uint8_t other = 0; other < slot; other++)
            assert(memcmp(seen[slot], seen[other], 6));
    }
    memcpy(addr, base, 6);
    host_slot_identity(addr, 9); /* out of range: no change */
    assert(!memcmp(addr, base, 6));
}

static void policy(void) {
    assert(host_slot_step(0, 1) == 1 && host_slot_step(3, 1) == 0);
    assert(host_slot_step(0, -1) == 3 && host_slot_step(2, -1) == 1);
    assert(host_slot_clamp(7) == 0);

    /* Dedicated slot sees only its entry; slot 1 sees legacy entries
     * but never a dedicated one. */
    uint8_t dedicated = (uint8_t)((1u << 2) | (1u << 3));
    assert(host_slot_entry_visible(2, 2, dedicated));
    assert(!host_slot_entry_visible(2, 0, dedicated));
    assert(!host_slot_entry_visible(2, 3, dedicated));
    assert(host_slot_entry_visible(0, 0, dedicated));
    assert(host_slot_entry_visible(0, 1, dedicated)); /* stranded legacy */
    assert(!host_slot_entry_visible(0, 2, dedicated));
    assert(!host_slot_entry_visible(0, 3, dedicated));

    /* Classic accept / BLE pairing gates. */
    assert(host_slot_classic_accept(0, 1, 0));
    assert(host_slot_classic_accept(2, 0, 0));  /* empty: pairing */
    assert(host_slot_classic_accept(2, 1, 1));  /* own peer */
    assert(!host_slot_classic_accept(2, 1, 0)); /* occupied, stranger */
    assert(host_slot_ble_pairing_allowed(0, 1, 0));
    assert(host_slot_ble_pairing_allowed(1, 0, 0));
    assert(host_slot_ble_pairing_allowed(1, 1, 1));
    assert(!host_slot_ble_pairing_allowed(1, 1, 0));

    /* Slot-1 eviction skips dedicated entries and wraps. */
    uint8_t next = 1;
    assert(host_slot_evict_index(&next, dedicated) == 1 && next == 2);
    assert(host_slot_evict_index(&next, dedicated) == 0 && next == 1);
    next = 3;
    assert(host_slot_evict_index(&next, (uint8_t)0x0Eu) == 0);
}

static void chord(void) {
    host_slot_chord_t c = {0};
    assert(host_slot_chord_step(&c, 0, 0, 1, 0) == 0); /* no Assistant */
    assert(host_slot_chord_step(&c, 1, 0, 1, 0) == 1);
    assert(c.masked_directions == 4u);                  /* Right masked */
    assert(host_slot_chord_step(&c, 1, 0, 1, 0) == 0); /* one per press */
    assert(host_slot_chord_step(&c, 0, 0, 1, 0) == 0);
    assert(c.masked_directions == 4u); /* mask survives Assistant release */
    assert(host_slot_chord_step(&c, 0, 0, 0, 0) == 0);
    assert(c.masked_directions == 0u);
    assert(host_slot_chord_step(&c, 1, 1, 0, 0) == -1);
    assert(c.masked_directions == 8u); /* Left masked */
    assert(host_slot_chord_step(&c, 1, 0, 0, 0) == 0);
    assert(host_slot_chord_step(&c, 1, 1, 1, 0) == 0); /* both: no step */
    assert(host_slot_chord_step(&c, 1, 0, 0, 0) == 0);
    assert(host_slot_chord_step(&c, 0, 0, 0, 0) == 0);
    assert(!c.latched);
    assert(host_slot_chord_step(&c, 1, 0, 1, 1) == 0); /* blocked */
    assert(!c.latched);
}

static void led(void) {
    host_slot_led_t led = {0};
    uint8_t orange, white;
    assert(!host_slot_led_step(&led, 0, &orange, &white));
    /* Slot 3 occupied: 3 white pulses, then amber tail. */
    host_slot_led_show(&led, 1000000u, 2, 1);
    assert(host_slot_led_step(&led, 1000000u, &orange, &white) && !white && !orange);
    assert(host_slot_led_step(&led, 1120000u, &orange, &white) && white == 255u);
    assert(host_slot_led_step(&led, 1300000u, &orange, &white) && !white);
    assert(host_slot_led_step(&led, 1480000u, &orange, &white) && white == 255u);
    assert(host_slot_led_step(&led, 1840000u, &orange, &white) && white == 255u);
    assert(host_slot_led_step(&led, 2200000u, &orange, &white) && orange == 255u && !white);
    assert(!host_slot_led_step(&led, 2800000u, &orange, &white));
    /* Slot 1 empty: 1 pulse, no tail. */
    host_slot_led_show(&led, 0, 0, 0);
    assert(host_slot_led_step(&led, 120000u, &orange, &white) && white == 255u);
    assert(host_slot_led_step(&led, 300000u, &orange, &white) && !white && !orange);
    assert(!host_slot_led_step(&led, 480000u, &orange, &white));
}

static void record(void) {
    host_slot_record_t r;
    /* Erased tail from a pre-host-slots blob: defaults, nothing applied. */
    memset(&r, 0xff, sizeof(r));
    g_host_slot_classic[0] = 3;
    assert(!host_slot_record_apply(&r));
    assert(g_host_slot_classic[0] == 0 && g_host_slot_ble[1] == 0);

    g_host_slot_classic[0] = 2;
    g_host_slot_classic[4] = 1;
    g_host_slot_ble[0] = 3;
    g_host_slot_ble[1] = 1;
    g_host_dedicated_classic[0] = (uint8_t)(1u << 2);
    g_host_dedicated_ble[1] = (uint8_t)(1u << 1);
    g_host_last_classic_valid[0][1] = 1;
    g_host_last_classic[0][1][0] = 0xAB;
    g_host_last_ble_valid[1][0] = 1;
    g_host_last_ble_type[1][0] = 1;
    g_host_last_ble[1][0][5] = 0xCD;
    host_slot_record_capture(&r);
    assert(sizeof(r) < 256u);

    memset(g_host_slot_classic, 0, sizeof(g_host_slot_classic));
    memset(g_host_slot_ble, 0, sizeof(g_host_slot_ble));
    memset(g_host_dedicated_classic, 0, sizeof(g_host_dedicated_classic));
    memset(g_host_dedicated_ble, 0, sizeof(g_host_dedicated_ble));
    memset(g_host_last_classic_valid, 0, sizeof(g_host_last_classic_valid));
    memset(g_host_last_ble_valid, 0, sizeof(g_host_last_ble_valid));
    assert(host_slot_record_apply(&r));
    assert(g_host_slot_classic[0] == 2 && g_host_slot_classic[4] == 1);
    assert(g_host_slot_ble[0] == 3 && g_host_slot_ble[1] == 1);
    assert(g_host_dedicated_classic[0] == (1u << 2));
    assert(g_host_dedicated_ble[1] == (1u << 1));
    assert(g_host_last_classic_valid[0][1] && g_host_last_classic[0][1][0] == 0xAB);
    assert(g_host_last_ble_valid[1][0] && g_host_last_ble_type[1][0] == 1);
    assert(g_host_last_ble[1][0][5] == 0xCD);

    /* Corruption anywhere: defaults, no partial apply. */
    r.classic_sel[0] ^= 1u;
    assert(!host_slot_record_apply(&r));
    assert(g_host_slot_classic[0] == 0 && g_host_slot_ble[0] == 0);
    /* Out-of-range field with a resealed CRC is still rejected. */
    host_slot_record_capture(&r);
    r.ble_sel[0] = 9;
    r.crc = host_slot_crc32((const uint8_t *)&r, (uint32_t)offsetof(host_slot_record_t, crc));
    assert(!host_slot_record_apply(&r));
    assert(g_host_slot_ble[0] == 0);
}

int main(void) {
    identity();
    policy();
    chord();
    led();
    record();
    return 0;
}

#pragma once
#include <stdint.h>
#include <stddef.h>

/* Radio and codec queries used during audio bring-up: HCI feature/buffer
 * parsing, fast-UART parameters and read-only codec register lists.
 * No codec power, output volume, jack routing or SAI writes here. */
#define AUDIO_PROBE_UART_HZ 24000000u
#define AUDIO_PROBE_UART_BAUD 1500000u
#define AUDIO_PROBE_UART_REG ((15u << 24) | 1u) /* OSR=16, SBR=1 */
_Static_assert(AUDIO_PROBE_UART_HZ / 16u == AUDIO_PROBE_UART_BAUD, "exact UART baud");

typedef struct {
    uint8_t fast_attempted, fast_command_ok, fast_verify_count, fallback;
    uint8_t features_valid, buffers_valid;
    uint16_t acl_bytes, acl_packets;
    uint8_t features[8];
} audio_probe_state_t;

/* Strictly validate a complete, successful Command Complete, excluding H4 type.
 * Do not interpret stale output after HCI timeout/short/failed responses. */
static int audio_probe_hci_complete(const uint8_t *e, size_t n, uint16_t opcode, size_t returns) {
    return n >= 6u + returns && n == 2u + (size_t)e[1] && e[0] == 0x0eu &&
           e[3] == (uint8_t)opcode && e[4] == (uint8_t)(opcode >> 8) && e[5] == 0u;
}

static int audio_probe_features(audio_probe_state_t *s, const uint8_t *e, size_t n) {
    s->features_valid = 0u;
    if (!audio_probe_hci_complete(e, n, 0x1003u, 8u))
        return 0;
    for (unsigned i = 0u; i < 8u; ++i)
        s->features[i] = e[6u + i];
    s->features_valid = 1u;
    return 1;
}

static int audio_probe_buffers(audio_probe_state_t *s, const uint8_t *e, size_t n) {
    s->buffers_valid = 0u;
    s->acl_bytes = s->acl_packets = 0u;
    if (!audio_probe_hci_complete(e, n, 0x1005u, 7u))
        return 0;
    s->acl_bytes = (uint16_t)e[6] | ((uint16_t)e[7] << 8);
    /* e[8] is synchronous (SCO) packet length, not ACL packet count. */
    s->acl_packets = (uint16_t)e[9] | ((uint16_t)e[10] << 8);
    if (!s->acl_bytes || !s->acl_packets)
        return 0;
    s->buffers_valid = 1u;
    return 1;
}

static void audio_probe_baud_params(uint8_t p[6]) {
    /* Broadcom Update_UART_Baudrate, opcode FC18: two reserved bytes + LE32.
     * Command shape cross-checked against btstack_chipset_bcm.c. */
    p[0] = p[1] = 0u;
    for (unsigned i = 0u; i < 4u; ++i)
        p[2u + i] = (uint8_t)(AUDIO_PROBE_UART_BAUD >> (8u * i));
}

/* WM8904 has an 8-bit register INDEX but 16-bit BIG-ENDIAN values. The old
 * generic 8-bit I2C scan saw only 0x89, not the complete device ID 0x8904. */
static uint16_t audio_probe_codec_word(const uint8_t b[2]) {
    return ((uint16_t)b[0] << 8) | b[1];
}

static const uint8_t k_audio_probe_codec_regs[] = {
    0x00u,                                    /* ID: read only; a WRITE would reset the chip */
    0x0cu, 0x0eu, 0x0fu, 0x12u,               /* power */
    0x14u, 0x15u, 0x16u,                      /* clocks */
    0x18u, 0x19u, 0x1au, 0x1bu,               /* digital interface */
    0x1eu, 0x1fu, 0x21u,                      /* DAC volume/mute */
    0x39u, 0x3au, 0x43u, 0x5au, 0x62u, 0x68u, /* headphone/servo/pump */
    0x6cu, 0x6fu, 0x70u, 0x74u, 0x75u, 0x76u, 0x77u, 0x78u /* sequencer/FLL */
};
static const uint8_t k_audio_probe_jack_regs[] = {
    0x00u, 0x03u, 0x04u, 0x05u, 0x06u, 0x07u,
    0x08u, 0x09u, 0x0au, 0x0bu}; /* Do NOT read interrupt registers 01/02: those clear latched events. */

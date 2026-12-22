#pragma once
#include <stdint.h>
#include "vendor/tiny_aes/aes.h" /* path works for host tests too */
/* SMP wire values are little-endian; AES ECB API uses FIPS byte order. */
static void ble_e(const uint8_t key[16], const uint8_t in[16], uint8_t out[16]) {
    uint8_t k[16], b[16];
    struct AES_ctx ctx;
    for (unsigned i = 0; i < 16; ++i) {
        k[i] = key[15 - i];
        b[i] = in[15 - i];
    }
    AES_init_ctx(&ctx, k);
    AES_ECB_encrypt(&ctx, b);
    for (unsigned i = 0; i < 16; ++i)
        out[i] = b[15 - i];
    volatile uint8_t *wipe = (volatile uint8_t *)&ctx;
    for (unsigned i = 0; i < sizeof(ctx); ++i)
        wipe[i] = 0;
    for (unsigned i = 0; i < 16; ++i) {
        k[i] = 0;
        b[i] = 0;
    }
}
static void ble_c1(const uint8_t r[16], const uint8_t req[7], const uint8_t rsp[7], uint8_t iat,
                   const uint8_t ia[6], const uint8_t ra[6], uint8_t out[16]) {
    uint8_t b[16], zero[16] = {0};
    b[0] = r[0] ^ iat;
    b[1] = r[1]; /* responder public address type = 0 */
    for (unsigned i = 0; i < 7; ++i) {
        b[i + 2] = r[i + 2] ^ req[i];
        b[i + 9] = r[i + 9] ^ rsp[i];
    }
    ble_e(zero, b, out);
    for (unsigned i = 0; i < 6; ++i) {
        out[i] ^= ra[i];
        out[i + 6] ^= ia[i];
    }
    ble_e(zero, out, out);
}
static void ble_s1(const uint8_t local_random[16], const uint8_t peer_random[16], uint8_t out[16]) {
    uint8_t b[16], zero[16] = {0};
    for (unsigned i = 0; i < 8; ++i) {
        b[i] = peer_random[i];
        b[i + 8] = local_random[i];
    }
    ble_e(zero, b, out);
}
static int ble_equal(const uint8_t *a, const uint8_t *b, unsigned n) {
    uint8_t diff = 0;
    for (unsigned i = 0; i < n; ++i)
        diff |= a[i] ^ b[i];
    return diff == 0;
}

#pragma once
#include <stdint.h>
#include "vendor/tiny_aes/aes.h" /* path works for host tests too */
/* SC crypto boundary: public keys, nonces, DHKey and resulting keys are HCI/SMP
 * little-endian. CMAC operates in the standard MSB-first byte convention.
 * No private scalar is generated in software or exported from the controller.
 */
static void sc_wipe(void *p, unsigned n) {
    volatile uint8_t *v = p;
    while (n--)
        *v++ = 0;
}
static void sc_reverse(uint8_t *d, const uint8_t *s, unsigned n) {
    for (unsigned i = 0; i < n; ++i)
        d[i] = s[n - 1 - i];
}
static void sc_double(uint8_t out[16], const uint8_t in[16]) {
    uint8_t carry = 0;
    for (int i = 15; i >= 0; --i) {
        uint8_t v = in[i];
        out[i] = (uint8_t)((v << 1) | carry);
        carry = v >> 7;
    }
    if (carry)
        out[15] ^= 0x87;
}
static void sc_cmac(const uint8_t key[16], const uint8_t *msg, unsigned n, uint8_t out[16]) {
    struct AES_ctx ctx;
    uint8_t l[16] = {0}, k1[16], k2[16], x[16] = {0};
    AES_init_ctx(&ctx, key);
    AES_ECB_encrypt(&ctx, l);
    sc_double(k1, l);
    sc_double(k2, k1);
    unsigned blocks = n ? (n + 15u) / 16u : 1u;
    for (unsigned block = 0; block < blocks; ++block) {
        unsigned start = block * 16u, count = n > start ? n - start : 0u;
        if (count > 16u)
            count = 16u;
        uint8_t b[16] = {0};
        for (unsigned i = 0; i < count; ++i)
            b[i] = msg[start + i];
        if (block == blocks - 1u) {
            if (count == 16u) {
                for (unsigned i = 0; i < 16u; ++i)
                    b[i] ^= k1[i];
            } else {
                b[count] = 0x80;
                for (unsigned i = 0; i < 16u; ++i)
                    b[i] ^= k2[i];
            }
        }
        for (unsigned i = 0; i < 16u; ++i)
            x[i] ^= b[i];
        AES_ECB_encrypt(&ctx, x);
        sc_wipe(b, sizeof(b));
    }
    for (unsigned i = 0; i < 16u; ++i)
        out[i] = x[i];
    sc_wipe(&ctx, sizeof(ctx));
    sc_wipe(l, 16);
    sc_wipe(k1, 16);
    sc_wipe(k2, 16);
    sc_wipe(x, 16);
}
static void sc_f4(const uint8_t u[32], const uint8_t v[32], const uint8_t nonce[16], uint8_t z,
                  uint8_t out[16]) {
    uint8_t m[65], k[16], result[16];
    sc_reverse(m, u, 32);
    sc_reverse(m + 32, v, 32);
    m[64] = z;
    sc_reverse(k, nonce, 16);
    sc_cmac(k, m, sizeof(m), result);
    sc_reverse(out, result, 16);
    sc_wipe(m, sizeof(m));
    sc_wipe(k, 16);
    sc_wipe(result, 16);
}
/* Address material follows SC A1/A2: type byte, then address MSB first. */
static void sc_address(uint8_t out[7], uint8_t type, const uint8_t wire[6]) {
    out[0] = type & 1u;
    sc_reverse(out + 1, wire, 6);
}
static void sc_f5(const uint8_t dh[32], const uint8_t na[16], const uint8_t nb[16],
                  const uint8_t a1[7], const uint8_t a2[7], uint8_t mac[16], uint8_t ltk[16]) {
    static const uint8_t salt[] = {0x6c, 0x88, 0x83, 0x91, 0xaa, 0xf5, 0xa5, 0x38,
                                   0x60, 0x37, 0x0b, 0xdb, 0x5a, 0x60, 0x83, 0xbe};
    uint8_t w[32], t[16], m[53], result[16];
    sc_reverse(w, dh, 32);
    sc_cmac(salt, w, 32, t);
    m[0] = 0;
    m[1] = 0x62;
    m[2] = 0x74;
    m[3] = 0x6c;
    m[4] = 0x65;
    sc_reverse(m + 5, na, 16);
    sc_reverse(m + 21, nb, 16);
    for (unsigned i = 0; i < 7u; ++i) {
        m[37 + i] = a1[i];
        m[44 + i] = a2[i];
    }
    m[51] = 1;
    m[52] = 0;
    sc_cmac(t, m, sizeof(m), result);
    sc_reverse(mac, result, 16);
    m[0] = 1;
    sc_cmac(t, m, sizeof(m), result);
    sc_reverse(ltk, result, 16);
    sc_wipe(w, 32);
    sc_wipe(t, 16);
    sc_wipe(m, sizeof(m));
    sc_wipe(result, 16);
}
static void sc_f6(const uint8_t mac[16], const uint8_t n1[16], const uint8_t n2[16],
                  const uint8_t io[3], const uint8_t a1[7], const uint8_t a2[7], uint8_t out[16]) {
    uint8_t m[65] = {0}, k[16], result[16];
    sc_reverse(m, n1, 16);
    sc_reverse(m + 16, n2, 16); /* R is 16 zero bytes, JW only */
    for (unsigned i = 0; i < 3u; ++i)
        m[48 + i] = io[i];
    for (unsigned i = 0; i < 7u; ++i) {
        m[51 + i] = a1[i];
        m[58 + i] = a2[i];
    }
    sc_reverse(k, mac, 16);
    sc_cmac(k, m, sizeof(m), result);
    sc_reverse(out, result, 16);
    sc_wipe(m, sizeof(m));
    sc_wipe(k, 16);
    sc_wipe(result, 16);
}

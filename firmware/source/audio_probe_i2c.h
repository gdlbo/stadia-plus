#pragma once

/* Include after main.c's LPI2C helpers (host tests supply a software model).
 * Index write + repeated START + two-byte receive, never a codec value write.
 * Every wait is bounded; publish output only after successful STOP. */
static int audio_probe_codec_read(uint32_t base, uint8_t reg, uint16_t *out) {
    uint8_t b[2];
    lpi2c_recover(base);
    if (lpi2c_wait_tx(base) < 0)
        return -1;
    LPI2C_MTDR(base) = 0x400u | (0x1au << 1);
    if (lpi2c_wait_tx(base) < 0)
        goto fail;
    LPI2C_MTDR(base) = reg;
    if (lpi2c_wait_tx(base) < 0)
        goto fail;
    LPI2C_MTDR(base) = 0x400u | (0x1au << 1) | 1u;
    if (lpi2c_wait_tx(base) < 0)
        goto fail;
    LPI2C_MTDR(base) = 0x101u; /* receive 2 bytes */
    if (lpi2c_wait_tx(base) < 0)
        goto fail;
    LPI2C_MTDR(base) = 0x200u;
    for (unsigned n = 0u; n < 2u; ++n) {
        int got = 0;
        for (uint32_t tries = 0u; tries < 100000u; ++tries) {
            if (LPI2C_MSR(base) & (1u << 10))
                goto fail;
            uint32_t v = LPI2C_MRDR(base);
            if (!(v & (1u << 14))) {
                b[n] = (uint8_t)v;
                got = 1;
                break;
            }
        }
        if (!got)
            goto fail;
    }
    if (lpi2c_wait_stop(base) < 0)
        goto fail;
    *out = audio_probe_codec_word(b);
    return 0;
fail:
    LPI2C_MTDR(base) = 0x200u;
    delay_cycles(5000u);
    lpi2c_recover(base);
    return -1;
}

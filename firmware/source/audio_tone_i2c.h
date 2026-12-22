#pragma once

/* WM8904 index + two BIG-ENDIAN value bytes; bounded waits and checked STOP.
 * A1 never includes this write-capable helper. */
static int audio_tone_codec_write(uint32_t base, uint8_t reg, uint16_t value) {
    lpi2c_recover(base);
    if (lpi2c_wait_tx(base) < 0)
        return -1;
    LPI2C_MTDR(base) = 0x400u | (0x1au << 1);
    if (lpi2c_wait_tx(base) < 0)
        goto fail;
    LPI2C_MTDR(base) = reg;
    if (lpi2c_wait_tx(base) < 0)
        goto fail;
    LPI2C_MTDR(base) = (uint8_t)(value >> 8);
    if (lpi2c_wait_tx(base) < 0)
        goto fail;
    LPI2C_MTDR(base) = (uint8_t)value;
    if (lpi2c_wait_tx(base) < 0)
        goto fail;
    LPI2C_MTDR(base) = 0x200u;
    if (lpi2c_wait_stop(base) == 0)
        return 0;
fail:
    LPI2C_MTDR(base) = 0x200u;
    delay_cycles(5000u);
    lpi2c_recover(base);
    return -1;
}

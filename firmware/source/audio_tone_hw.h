#pragma once

/* i.MX RT1061 SAI1 clock/pin ownership for a bounded local output test.
 * No PLL1/2/3, CPU/USB/UART clocks or unrelated pin/clock fields are changed.
 * Exact field definitions cross-checked against NXP MIMXRT1061.h/fsl_clock.
 * The actual GPR1 is AC004; main.c's historical GPIO macro starts at GPR26!
 */
#define TONE_PLL REG32(0x400d8070u)
#define TONE_NUM REG32(0x400d8080u)
#define TONE_DEN REG32(0x400d8090u)
#define TONE_MISC2 REG32(0x400d8170u)
#define TONE_CSCMR1 REG32(0x400fc01cu)
#define TONE_CS1CDR REG32(0x400fc028u)
#define TONE_GPR1 REG32(0x400ac004u)
#define TONE_TCSR REG32(0x40384008u)
#define TONE_TCR1 REG32(0x4038400cu)
#define TONE_TCR2 REG32(0x40384010u)
#define TONE_TCR3 REG32(0x40384014u)
#define TONE_TCR4 REG32(0x40384018u)
#define TONE_TCR5 REG32(0x4038401cu)
#define TONE_TDR REG32(0x40384020u)
#define TONE_TFR REG32(0x40384040u)
#define TONE_TMR REG32(0x40384060u)
#define TONE_PLL_AUDIO_DIV_MASK 0x00808000u
#define TONE_SAI_GATE_MASK (3u << 18)
#define TONE_TCSR_ENABLE ((1u << 31) | (1u << 28))
#define TONE_TCSR_ERRORS ((1u << 18) | (1u << 19))
#define TONE_MCLK 12288000u
#define TONE_BCLK 1536000u

static const uint32_t k_tone_pin_regs[] = {
    0x401f8120u, 0x401f8134u, 0x401f8130u, 0x401f8138u, /* mux MCLK/BCLK/DATA/SYNC */
    0x401f8310u, 0x401f8324u, 0x401f8320u, 0x401f8328u, /* pads */
    0x401f858cu, 0x401f85a8u, 0x401f85acu               /* daisy selections */
};
typedef struct {
    uint32_t pll, num, den, misc2, cscmr1, cs1cdr, gpr1, gate;
    uint32_t pins[sizeof(k_tone_pin_regs) / sizeof(k_tone_pin_regs[0])];
    uint32_t tx[7];
    uint8_t owned;
} audio_tone_hw_t;

static void audio_tone_hw_restore(audio_tone_hw_t *s) {
    if (!s->owned)
        return;
    TONE_TCSR = 0u;
    TONE_TCSR = (1u << 24) | (1u << 25);
    TONE_TCSR = 0u; /* reset idle FIFO */
    TONE_TCR1 = s->tx[0];
    TONE_TCR2 = s->tx[1];
    TONE_TCR3 = s->tx[2];
    TONE_TCR4 = s->tx[3];
    TONE_TCR5 = s->tx[4];
    TONE_TMR = s->tx[5];
    TONE_TCSR = s->tx[6];
    for (unsigned i = 0u; i < sizeof(k_tone_pin_regs) / sizeof(k_tone_pin_regs[0]); ++i)
        REG32(k_tone_pin_regs[i]) = s->pins[i];
    TONE_GPR1 = (TONE_GPR1 & ~0x80007u) | (s->gpr1 & 0x80007u);
    TONE_CSCMR1 = (TONE_CSCMR1 & ~0xc00u) | (s->cscmr1 & 0xc00u);
    TONE_CS1CDR = (TONE_CS1CDR & ~0x1ffu) | (s->cs1cdr & 0x1ffu);
    TONE_PLL = (1u << 16) | (1u << 12); /* bypass/off before restoring fractions */
    TONE_NUM = s->num;
    TONE_DEN = s->den;
    TONE_MISC2 = (TONE_MISC2 & ~TONE_PLL_AUDIO_DIV_MASK) | (s->misc2 & TONE_PLL_AUDIO_DIV_MASK);
    TONE_PLL = s->pll & ~(1u << 31); /* LOCK is read-only */
    CCM_CCGR5 = (CCM_CCGR5 & ~TONE_SAI_GATE_MASK) | (s->gate & TONE_SAI_GATE_MASK);
    s->owned = 0u;
}

/* Return -2 if another subsystem owns SAI1/PLL4, -1 on lock timeout. */
static int audio_tone_hw_begin(audio_tone_hw_t *s) {
    *s = (audio_tone_hw_t){0};
    if ((CCM_CCGR5 & TONE_SAI_GATE_MASK) || ((TONE_PLL & (1u << 13)) && !(TONE_PLL & (1u << 12))))
        return -2;
    s->pll = TONE_PLL;
    s->num = TONE_NUM;
    s->den = TONE_DEN;
    s->misc2 = TONE_MISC2;
    s->cscmr1 = TONE_CSCMR1;
    s->cs1cdr = TONE_CS1CDR;
    s->gpr1 = TONE_GPR1;
    s->gate = CCM_CCGR5;
    for (unsigned i = 0u; i < sizeof(k_tone_pin_regs) / sizeof(k_tone_pin_regs[0]); ++i)
        s->pins[i] = REG32(k_tone_pin_regs[i]);
    CCM_CCGR5 |= TONE_SAI_GATE_MASK;
    s->tx[0] = TONE_TCR1;
    s->tx[1] = TONE_TCR2;
    s->tx[2] = TONE_TCR3;
    s->tx[3] = TONE_TCR4;
    s->tx[4] = TONE_TCR5;
    s->tx[5] = TONE_TMR;
    s->tx[6] = TONE_TCSR & 0xf0001f03u;
    s->owned = 1u;
    TONE_TCSR = 0u;
    /* PLL4 = 24 MHz * (32 + 768/1000) = 786.432 MHz; postdiv /1.
     * SAI1 root selects PLL4 (mux 2), /4 /16 = MCLK 12.288 MHz. */
    TONE_PLL = (1u << 16) | (1u << 12);
    TONE_NUM = 768u;
    TONE_DEN = 1000u;
    TONE_MISC2 &= ~TONE_PLL_AUDIO_DIV_MASK;
    TONE_PLL = 32u | (2u << 19) | (1u << 13) | (1u << 16);
    uint32_t start = ux_now_us();
    int locked = 0;
    for (uint32_t tries = 0u; tries < 1000000u; ++tries) {
        if (TONE_PLL & (1u << 31)) {
            locked = 1;
            break;
        }
        if ((uint32_t)(ux_now_us() - start) >= 100000u)
            break;
    }
    if (!locked) {
        audio_tone_hw_restore(s);
        return -1;
    }
    TONE_PLL &= ~(1u << 16);
    TONE_CSCMR1 = (TONE_CSCMR1 & ~0xc00u) | (2u << 10);
    TONE_CS1CDR = (TONE_CS1CDR & ~0x1ffu) | (3u << 6) | 15u;
    TONE_GPR1 = (TONE_GPR1 & ~7u) | (1u << 19); /* MCLK1=SAI1 root, output direction */
    for (unsigned i = 0u; i < 4u; ++i)
        REG32(k_tone_pin_regs[i]) = 3u;
    for (unsigned i = 4u; i < 8u; ++i)
        REG32(k_tone_pin_regs[i]) = 0x10b0u;
    for (unsigned i = 8u; i < 11u; ++i)
        REG32(k_tone_pin_regs[i]) = 1u;
    TONE_TCSR = (1u << 24) | (1u << 25);
    TONE_TCSR = 0u;
    TONE_TCR1 = 16u;
    TONE_TCR2 = (1u << 26) | (1u << 25) | (1u << 24) | 3u; /* MCLK1 / (2*(3+1)), master */
    TONE_TCR3 = 1u << 16;                                  /* DATA00 only */
    TONE_TCR4 = (1u << 16) | (15u << 8) | (1u << 4) | (1u << 3) | (1u << 1) | 1u;
    TONE_TCR5 = (15u << 24) | (15u << 16) | (15u << 8); /* two 16-bit MSB-first words */
    TONE_TMR = 0u;
    return 0;
}

static uint32_t audio_tone_hw_fifo(void) {
    uint32_t v = TONE_TFR;
    return (((v >> 16) & 63u) - (v & 63u)) & 63u;
}

static void audio_tone_hw_frame(int16_t l, int16_t r) {
    TONE_TDR = (uint16_t)l;
    TONE_TDR = (uint16_t)r;
}

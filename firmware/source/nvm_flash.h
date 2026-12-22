#pragma once
/* Persistent-record store for the unused tail of Application slot A.
 *
 * Access is through raw FlexSPI IP commands that reuse the LUT sequences the
 * boot configuration already installed.  The BootROM flash driver is not used:
 * its init() reconfigures FlexSPI while this very image executes from it.
 *
 * The record address is fixed and every step is bounded, so a failure can only
 * skip persistence - never touch another sector. */

#define NVM_SECTOR_ADDR 0x60027000u
/* FlexSPI IP commands take a flash offset, not the AHB address. */
#define NVM_FSPI_OFF(a) (((a) >= 0x60000000u) ? ((a) - 0x60000000u) : (a))

/* ---- Raw FlexSPI path (diagnostics / fallback) --------------------------- */
#define FSPI_BASE 0x402A8000u
#define FSPI_INTR REG32(FSPI_BASE + 0x14u)
#define FSPI_IPCR0 REG32(FSPI_BASE + 0xA0u)
#define FSPI_IPCR1 REG32(FSPI_BASE + 0xA4u)
#define FSPI_IPCR2 REG32(FSPI_BASE + 0xA8u)
#define FSPI_IPCMD REG32(FSPI_BASE + 0xB0u)
#define FSPI_IPRXFCR REG32(FSPI_BASE + 0xB8u)
#define FSPI_IPTXFCR REG32(FSPI_BASE + 0xBCu)
#define FSPI_RFDR(n) REG32(FSPI_BASE + 0x100u + (uint32_t)(n) * 4u)
#define FSPI_TFDR(n) REG32(FSPI_BASE + 0x180u + (uint32_t)(n) * 4u)
#define FSPI_IPTXFSTS REG32(FSPI_BASE + 0xF4u)
#define FSPI_IPRXFSTS REG32(FSPI_BASE + 0xF0u)
#define FSPI_LUT(n) REG32(FSPI_BASE + 0x200u + (uint32_t)(n) * 4u)

#define FSPI_INTR_IPCMDDONE (1u << 0)

static uint32_t g_fspi_dbg[8];

#define LUT_OP(i) (((i) >> 10) & 0x3Fu)
#define LUT_OPERAND(i) ((i) & 0xFFu)
#define LUT_OP_CMD 1u
#define LUT_OP_ADDR 2u
#define LUT_OP_WRITE 8u

static int nvm_find_seq(uint8_t opcode) {
    for (uint32_t seq = 0u; seq < 16u; ++seq) {
        uint32_t i0 = FSPI_LUT(seq * 4u) & 0xFFFFu;
        if (LUT_OP(i0) == LUT_OP_CMD && LUT_OPERAND(i0) == opcode) {
            return (int)seq;
        }
    }
    return -1;
}

static int nvm_find_program_seq(void) {
    for (uint32_t seq = 0u; seq < 16u; ++seq) {
        uint32_t w0 = FSPI_LUT(seq * 4u);
        uint32_t w1 = FSPI_LUT(seq * 4u + 1u);
        uint32_t i0 = w0 & 0xFFFFu, i1 = (w0 >> 16) & 0xFFFFu;
        uint32_t i2 = w1 & 0xFFFFu;
        if (LUT_OP(i0) == LUT_OP_CMD && LUT_OPERAND(i0) == 0x02u && LUT_OP(i1) == LUT_OP_ADDR &&
            LUT_OP(i2) == LUT_OP_WRITE) {
            return (int)seq;
        }
    }
    return -1;
}

static int nvm_find_erase_seq(void) {
    for (uint32_t seq = 0u; seq < 16u; ++seq) {
        uint32_t w0 = FSPI_LUT(seq * 4u);
        uint32_t i0 = w0 & 0xFFFFu, i1 = (w0 >> 16) & 0xFFFFu;
        if (LUT_OP(i0) == LUT_OP_CMD && (LUT_OPERAND(i0) == 0x20u || LUT_OPERAND(i0) == 0xD8u) &&
            LUT_OP(i1) == LUT_OP_ADDR) {
            return (int)seq;
        }
    }
    return -1;
}

/* Install sector-erase (seq 5) and page-program (seq 9) LUT sequences into
 * slots the boot LUT may have left empty.  Only call after confirming the
 * slots are empty; overwriting a live sequence would break XIP reads.  These
 * are the standard 1-pad NOR opcodes (SE4K 0x20, PP 0x02 + 24-bit address). */
static void nvm_install_lut(void) {
    REG32(FSPI_BASE + 0x18u) = 0x5AF05AF0u; /* LUTKEY */
    REG32(FSPI_BASE + 0x1Cu) = 0x2u;        /* LUTCR unlock */
    FSPI_LUT(20u) = 0x0420u;                /* seq5: CMD 0x20 (SE4K) */
    FSPI_LUT(21u) = 0x0818u;                /*       RADDR 24-bit (critical!) */
    FSPI_LUT(22u) = 0x0000u;                /*       STOP */
    FSPI_LUT(23u) = 0x0000u;
    FSPI_LUT(36u) = 0x0402u;         /* seq9: CMD 0x02 (PP) */
    FSPI_LUT(37u) = 0x0818u;         /*       RADDR 24-bit */
    FSPI_LUT(38u) = 0x2004u;         /*       WRITE 4 bytes */
    FSPI_LUT(39u) = 0x0000u;         /*       STOP */
    REG32(FSPI_BASE + 0x1Cu) = 0x1u; /* LUTCR lock */
}

/* Invalidate the D-cache for a byte range, matching the stock SCB->DCIMVAC
 * loop in 0x6005ee58.  After BEE is (re)programmed the CPU must fetch again
 * from NOR through the decrypt path instead of returning stale ciphertext. */
static void nvm_dcache_invalidate(uint32_t addr, uint32_t len) {
    uint32_t a = addr & ~31u;
    uint32_t end = (addr + len + 31u) & ~31u;
    __asm__ volatile("dsb sy" ::: "memory");
    for (; a < end; a += 32u) {
        REG32(0xE000EF5Cu) = a; /* SCB->DCIMVAC */
    }
    __asm__ volatile("dsb sy" ::: "memory");
    __asm__ volatile("isb sy" ::: "memory");
}

static int nvm_wait_done(void) {
    for (uint32_t t = 0u; t < 20000000u; ++t) {
        uint32_t intr = FSPI_INTR;
        if (intr & (1u << 1)) {
            FSPI_INTR = 0xFFFFFFFFu;
            return -1;
        }
        if (intr & FSPI_INTR_IPCMDDONE) {
            FSPI_INTR = 0xFFFFFFFFu;
            return 0;
        }
    }
    FSPI_INTR = 0xFFFFFFFFu;
    return -2;
}

static int nvm_run_seq(uint32_t seq, uint32_t addr, uint32_t bytes, const uint8_t *tx) {
    FSPI_INTR = 0xFFFFFFFFu;
    FSPI_IPCR0 = NVM_FSPI_OFF(addr);
    FSPI_IPCR1 = (bytes & 0xFFFFu) | (seq << 16);
    FSPI_IPCMD = 1u;
    if (tx) {
        uint32_t words = (bytes + 3u) / 4u;
        for (uint32_t i = 0u; i < words; ++i) {
            uint32_t spins = 0u;
            while ((FSPI_IPTXFSTS & 0xFFFFu) == 0u && ++spins < 2000000u) {
            }
            uint32_t w = 0u;
            for (uint32_t b = 0u; b < 4u; ++b) {
                uint32_t k = i * 4u + b;
                if (k < bytes)
                    w |= (uint32_t)tx[k] << (8u * b);
            }
            FSPI_TFDR(i & 15u) = w;
        }
    }
    return nvm_wait_done();
}

static int nvm_read_status(uint32_t *out) {
    int rs = nvm_find_seq(0x05u);
    if (rs < 0)
        return -1;
    g_fspi_dbg[0] = FSPI_INTR;
    FSPI_IPRXFCR = 0x1u;
    FSPI_IPRXFCR = 0x0u;
    FSPI_IPCR2 = 0u;
    FSPI_INTR = 0xFFFFFFFFu;
    g_fspi_dbg[1] = FSPI_INTR;
    FSPI_IPCR0 = 0u;
    FSPI_IPCR1 = 1u | ((uint32_t)rs << 16);
    FSPI_IPCMD = 1u;
    g_fspi_dbg[2] = FSPI_INTR;
    int rc = nvm_wait_done();
    g_fspi_dbg[3] = FSPI_INTR;
    g_fspi_dbg[4] = (uint32_t)rc;
    if (rc != 0)
        return -2;
    *out = FSPI_RFDR(0) & 0xFFu;
    g_fspi_dbg[5] = FSPI_IPRXFSTS;
    return 0;
}

static int nvm_ip_read(uint32_t addr, uint8_t *out, uint32_t len) {
    int rs = nvm_find_seq(0xEBu);
    if (rs < 0)
        return -1;
    FSPI_IPRXFCR = 0x1u;
    FSPI_IPRXFCR = 0x0u;
    FSPI_IPCR2 = 0u;
    FSPI_INTR = 0xFFFFFFFFu;
    FSPI_IPCR0 = NVM_FSPI_OFF(addr);
    FSPI_IPCR1 = (len & 0xFFFFu) | ((uint32_t)rs << 16);
    FSPI_IPCMD = 1u;
    if (nvm_wait_done() != 0)
        return -2;
    for (uint32_t i = 0u; i < (len + 3u) / 4u; ++i) {
        uint32_t w = FSPI_RFDR(0);
        for (uint32_t b = 0u; b < 4u; ++b) {
            uint32_t k = i * 4u + b;
            if (k < len)
                out[k] = (uint8_t)(w >> (8u * b));
        }
    }
    return 0;
}

/* Legacy raw writer, kept only so the diagnostics can compare paths. */
static int nvm_flash_write(const void *data, uint32_t len) {
    if (len == 0u || len > 4096u)
        return -1;
    int we = nvm_find_seq(0x06u);
    int er = nvm_find_erase_seq();
    int pg = nvm_find_program_seq();
    if (we < 0 || er < 0 || pg < 0)
        return -2;
    FSPI_IPCR2 = 0u;
    if (nvm_run_seq((uint32_t)we, 0u, 0u, 0) != 0)
        return -3;
    if (nvm_run_seq((uint32_t)er, NVM_SECTOR_ADDR, 0u, 0) != 0)
        return -4;
    const uint8_t *src = (const uint8_t *)data;
    for (uint32_t off = 0u; off < len; off += 256u) {
        uint32_t chunk = len - off;
        if (chunk > 256u)
            chunk = 256u;
        if (nvm_run_seq((uint32_t)we, 0u, 0u, 0) != 0)
            return -5;
        FSPI_IPTXFCR = 0x1u;
        FSPI_IPTXFCR = 0x0u;
        if (nvm_run_seq((uint32_t)pg, NVM_SECTOR_ADDR + off, chunk, src + off) != 0) {
            return -6;
        }
    }
    return 0;
}

/* Flash program/erase executed from DTCM.  Running this from XIP is exactly
 * what made the IP commands complete without reaching the NOR: the controller
 * starves them while the core keeps fetching from the same flash.  Placing the
 * routine in .data gets it copied to DTCM by the scatter init, so it runs with
 * the flash fully available to the IP engine. */
__attribute__((section(".data"), used)) static int nvm_hw_write(uint32_t we, uint32_t er,
                                                                uint32_t pg, uint32_t ws,
                                                                const uint8_t *data, uint32_t len) {
    volatile uint32_t *const INTR = (volatile uint32_t *)0x402A8014u;
    volatile uint32_t *const IPCR0 = (volatile uint32_t *)0x402A80A0u;
    volatile uint32_t *const IPCR1 = (volatile uint32_t *)0x402A80A4u;
    volatile uint32_t *const IPCR2 = (volatile uint32_t *)0x402A80A8u;
    volatile uint32_t *const IPCMD = (volatile uint32_t *)0x402A80B0u;
    volatile uint32_t *const IPTXFCR = (volatile uint32_t *)0x402A80BCu;
    volatile uint32_t *const IPTXFSTS = (volatile uint32_t *)0x402A80F4u;
    volatile uint32_t *const TFDR = (volatile uint32_t *)0x402A8180u;

    *IPCR2 = 0u;

    /* wait for an IP command slot */
    for (uint32_t t = 0u; t < 20000000u; ++t) {
        if (*INTR & 1u) {
            *INTR = 1u;
            break;
        }
    }

    /* Clear Block Protect: a boot-loaded FCB leaves BP bits set, which makes
     * erase and program silently do nothing. */
    if (ws) {
        *IPCR1 = (we << 16);
        *IPCR0 = 0u;
        *IPCMD = 1u;
        for (uint32_t t = 0u; t < 2000000u; ++t) {
            if (*INTR & 1u) {
                *INTR = 1u;
                break;
            }
        }
        *IPTXFCR = 1u;
        *IPTXFCR = 0u;
        *IPCR0 = 0u;
        *IPCR1 = 1u | (ws << 16);
        *IPCMD = 1u;
        for (uint32_t t = 0u; t < 2000000u; ++t) {
            if ((*IPTXFSTS & 0xFFFFu) != 0u)
                break;
        }
        *TFDR = 0x00000000u; /* SR = 0: no BP, no SRP, no QE change */
        for (uint32_t t = 0u; t < 20000000u; ++t) {
            if (*INTR & 1u) {
                *INTR = 1u;
                break;
            }
        }
    }

    /* erase: Write Enable first, then sector erase */
    *IPCR1 = (we << 16);
    *IPCR0 = 0u;
    *IPCMD = 1u;
    {
        int done = 0;
        for (uint32_t t = 0u; t < 2000000u; ++t) {
            if (*INTR & 1u) {
                *INTR = 1u;
                done = 1;
                break;
            }
        }
        if (!done)
            return -1;
    }

    *IPCR0 = NVM_FSPI_OFF(NVM_SECTOR_ADDR);
    *IPCR1 = (er << 16);
    *IPCMD = 1u;
    {
        int done = 0;
        for (uint32_t t = 0u; t < 20000000u; ++t) {
            if (*INTR & 1u) {
                *INTR = 1u;
                done = 1;
                break;
            }
        }
        if (!done)
            return -2;
    }

    /* program in 256-byte pages */
    for (uint32_t off = 0u; off < len; off += 256u) {
        uint32_t chunk = len - off;
        if (chunk > 256u)
            chunk = 256u;

        *IPCR1 = (we << 16);
        *IPCR0 = 0u;
        *IPCMD = 1u;
        {
            int done = 0;
            for (uint32_t t = 0u; t < 2000000u; ++t) {
                if (*INTR & 1u) {
                    *INTR = 1u;
                    done = 1;
                    break;
                }
            }
            if (!done)
                return -2;
        }

        *IPTXFCR = 1u; /* flush TX FIFO */
        *IPTXFCR = 0u;

        *IPCR0 = NVM_FSPI_OFF(NVM_SECTOR_ADDR + off);
        *IPCR1 = chunk | (pg << 16);
        *IPCMD = 1u;

        uint32_t words = (chunk + 3u) / 4u;
        for (uint32_t i = 0u; i < words; ++i) {
            for (uint32_t s = 0u; s < 2000000u; ++s) {
                if ((*IPTXFSTS & 0xFFFFu) != 0u)
                    break;
            }
            uint32_t w = 0xFFFFFFFFu;
            uint32_t base = i * 4u;
            w = 0u;
            for (uint32_t b = 0u; b < 4u; ++b) {
                uint32_t k = base + b;
                uint32_t v = (k < chunk) ? data[off + k] : 0xFFu;
                w |= v << (8u * b);
            }
            *TFDR = w;
        }
        {
            int done = 0;
            for (uint32_t t = 0u; t < 20000000u; ++t) {
                if (*INTR & 1u) {
                    *INTR = 1u;
                    done = 1;
                    break;
                }
            }
            if (!done)
                return -3;
        }
    }
    return 0;
}

static uint32_t nvm_crc32(const void *data, uint32_t len) {
    const uint8_t *p = (const uint8_t *)data;
    uint32_t crc = 0xFFFFFFFFu;
    for (uint32_t i = 0u; i < len; ++i) {
        crc ^= p[i];
        for (uint32_t b = 0u; b < 8u; ++b) {
            crc = (crc >> 1) ^ (0xEDB88320u & (0u - (crc & 1u)));
        }
    }
    return ~crc;
}

/* ==================================================================== *
 *  Persistence diagnostics (research; nothing here is trusted at boot).
 *
 *  The stock firmware saves through three layers that we do NOT have:
 *    1. BootROM flexspi_nor driver, pointer published at *(0x2001BC9C)
 *       (its own source is *(0x0020001C) inside the BootROM);
 *    2. BEE Region 1 (AES-128-ECB) over NOR 0x60006000..0x6003FFFF with the
 *       OTP key -- once enabled, AHB reads decrypt and AHB writes encrypt
 *       transparently, so KVS becomes ordinary memory;
 *    3. the KVS partition on top of that.
 *
 *  These helpers only READ state and compute a few addresses.  They never
 *  call the BootROM driver's init() (that hangs an XIP application) and
 *  never erase.  See docs/persistence-re.md for the evidence.
 * ==================================================================== */

/* RT1060 BEE register map (MIMXRT1062.h BEE_Type):
 *   0x00 CTRL, 0x04 ADDR_OFFSET0, 0x08 ADDR_OFFSET1,
 *   0x0C..0x18 AES_KEY0_W0..W3 (write-only),
 *   0x1C STATUS (bit 8 = BEE_IDLE),
 *   0x20..0x3C CTR_NONCE0/1 (write-only),
 *   0x40 REGION1_TOP (exclusive), 0x44 REGION1_BOT.
 * The stock firmware programmes region 1 through BEE+0x44 (bottom) and
 * BEE+0x40 (top); see 0x60052378 idx==1 path. */
#define BEE_BASE 0x403EC000u
#define BEE_CTRL REG32(BEE_BASE + 0x00u)
#define BEE_ADDR_OFFSET0 REG32(BEE_BASE + 0x04u)
#define BEE_ADDR_OFFSET1 REG32(BEE_BASE + 0x08u)
#define BEE_STATUS REG32(BEE_BASE + 0x1Cu)
#define BEE_REGION1_TOP REG32(BEE_BASE + 0x40u)
#define BEE_REGION1_BOT REG32(BEE_BASE + 0x44u)
/* IOMUXC_GPR FAC/BEE gates: GPR11[BEE_DE_RX_EN] bits 8..11 enable AHB read
 * decryption per FAC region; GPR18/19..GPR24/25 hold the FAC windows. */
#define IOMUXC_GPR_BASE 0x400AC000u
#define IOMUXC_GPR11 REG32(IOMUXC_GPR_BASE + 0x2Cu)
#define IOMUXC_GPR(n) REG32(IOMUXC_GPR_BASE + 4u * (n))
#define SCB_DCIMVAC REG32(0xE000EF5Cu) /* invalidate D-cache by VA */
#define CCM_CCGR4 REG32(0x400FC078u)
#define OCOTP_BASE 0x401F4000u

#define FSPI_LUTKEY REG32(FSPI_BASE + 0x18u)
#define FSPI_LUTCR REG32(FSPI_BASE + 0x1Cu)

#define KVS_USER_ADDR 0x60028000u
#define KVS_BT_ADDR 0x60030000u
#define KVS_FACTORY_ADDR 0x60038000u
#define KVS_BOOT_ADDR 0x6003C000u

#define ROM_TREE_PTR_ADDR 0x0020001Cu /* BootROM: flexspi_nor driver pointer */
#define APP_DRIVER_SLOT 0x2001BC9Cu   /* where the app caches that pointer */

typedef struct {
    uint32_t ptr;     /* *(ROM_TREE_PTR_ADDR) / *(APP_DRIVER_SLOT)       */
    uint32_t slot;    /* contents of APP_DRIVER_SLOT at our boot        */
    uint32_t version; /* first word of the driver struct, if readable   */
    uint32_t drv[6];  /* first words of the driver struct               */
    uint8_t ok;       /* 1 if the driver pointer looked plausible       */
} nvm_rom_info_t;

static int nvm_ptr_plausible(uint32_t p) {
    return (p >= 0x00200000u && p < 0x00280000u) || (p >= 0x20000000u && p < 0x20080000u) ||
           (p >= 0x20200000u && p < 0x20210000u);
}

static void nvm_probe_rom(nvm_rom_info_t *info) {
    info->ptr = *(const volatile uint32_t *)ROM_TREE_PTR_ADDR;
    info->slot = *(const volatile uint32_t *)APP_DRIVER_SLOT;
    info->version = 0u;
    for (uint32_t i = 0u; i < 6u; ++i)
        info->drv[i] = 0u;
    info->ok = 0u;

    /* Prefer whatever the boot loader left in our RAM slot; fall back to
     * the BootROM pointer.  Only read, never call. */
    uint32_t drv = nvm_ptr_plausible(info->slot) ? info->slot : info->ptr;
    if (!nvm_ptr_plausible(drv))
        return;

    /* Cheap sanity: a version word is usually small (< 0x10000) and the
     * first entries are code pointers in ROM or SRAM. */
    uint32_t v = *(const volatile uint32_t *)drv;
    info->version = v;
    for (uint32_t i = 0u; i < 6u; ++i) {
        info->drv[i] = ((const volatile uint32_t *)drv)[i];
    }
    info->ok = (v < 0x10000u) ? 1u : 2u; /* 2 = pointer but odd version */
}

/* Read a small window as the CPU currently sees it (decrypted if BEE is
 * active, ciphertext otherwise).  Copies up to `len` bytes into `out`. */
static void nvm_cpu_peek(uint32_t addr, uint8_t *out, uint32_t len) {
    const volatile uint8_t *p = (const volatile uint8_t *)addr;
    for (uint32_t i = 0u; i < len; ++i)
        out[i] = p[i];
}

/* Does this 64-byte window start like a KVS sector header (0xABCD)? */
static int nvm_looks_kvs(const uint8_t *w) {
    return (w[0] == 0xCDu && w[1] == 0xABu);
}

/* Count how many 16-byte blocks in the first `nbytes` are all-0xFF
 * (ciphertext of erased flash is high-entropy, plaintext erased is 0xFF). */
static uint32_t nvm_ff_blocks(const uint8_t *w, uint32_t nbytes) {
    uint32_t blocks = 0u;
    for (uint32_t off = 0u; off + 16u <= nbytes; off += 16u) {
        uint32_t all = 1u;
        for (uint32_t i = 0u; i < 16u; ++i) {
            if (w[off + i] != 0xFFu) {
                all = 0u;
                break;
            }
        }
        blocks += all;
    }
    return blocks;
}

#include <stddef.h>
#include <stdint.h>
#if STADIA_STARTUP_WATCHDOG_MODEL
#include "startup_watchdog_model.h"
static startup_watchdog_t watchdog_model;
static __attribute__((noinline)) void watchdog_model_poll(uint32_t now_us) {
    (void)startup_watchdog_progress(&watchdog_model, now_us);
}
#endif
#include "bcm43458f_hcd.h"
#include "bt_hid.h"
#include "usb_cdc.h"
#include "led_control.h"
#include "assistant_ux.h"
#include "report_pacer.h"
#include "battery_alert.h"
#include "rumble_adapt.h"
static battery_alert_t g_battery_alert;
/* Wireless report pacing (see report_pacer.h). */
#define REPORT_CLASSIC_MIN_US 8000u
#define REPORT_BLE_MIN_US 7500u
#define REPORT_SWITCH_US 15000u
#define REPORT_KEEPALIVE_US 20000u
/* BLE: with slave latency 0 the link is serviced every interval anyway, so
 * duplicate idle reports only queue stale ACL packets. Changes still go
 * out at REPORT_BLE_MIN_US; the keepalive just proves liveness. */
#define REPORT_BLE_KEEPALIVE_US 100000u
static report_pacer_t g_report_pacer;
#if STADIA_A20
#include "a20_tuning.h"
#include "macro.h"
#include "audio_rumble.h"
static macro_slot_t g_macro_slots[MACRO_SLOTS];
static macro_state_t g_macro_state = {.active = -1};
static uint8_t g_macro_led; /* a macro is playing: status light shows it */
/* Tournament lock blocks macro playback and edits (see macro_apply's
 * locked argument and SET_MACRO); reads stay open. */
static int macro_locked(void) {
    return tournament_locked();
}
static uint8_t g_a20_cal_request;
static uint8_t g_a20_led_refresh;          /* calibration state changed: redraw LED */
static volatile uint8_t g_usb_restart_req; /* re-enumerate USB (debug mode change) */
static volatile uint16_t g_usb_restart_wait;
static uint8_t g_a20_battery_flags;
static uint8_t g_a20_transaction;
#endif
#ifndef STADIA_NOR
#define STADIA_NOR 0
#endif
#if STADIA_A20
static uint8_t g_stick_calibrating;
static uint8_t g_stick_center_calibrated;
static uint16_t g_stick_center_cal[4];
static uint16_t g_a20_adc_baseline[4];
static uint8_t g_a20_reset_centers;
static uint8_t g_cal_autosave; /* app-requested calibration persists itself */
#endif
#if STADIA_ASSISTANT_BRIGHTNESS
#include "assistant_brightness.h"
#endif
#if STADIA_START_RECONNECT
#include "start_reconnect.h"
#endif
#if STADIA_BLE_RECONNECT_FIX
#include "ble_reconnect_policy.h"
#endif
#if STADIA_XBOX_AUDIO_PROBE
#include "audio_probe.h"
static audio_probe_state_t g_audio_probe;
#endif
#if STADIA_XBOX_AUDIO_TONE || STADIA_XBOX_A2DP
#include "audio_tone.h"
#endif
#if STADIA_XBOX_AUDIO_TONE
static void audio_tone_command(void);
static void audio_tone_print_result(void);
#endif
#if STADIA_XBOX_A2DP
static void a2dp_print_status(void);
void SAI1_Audio_IRQHandler(void);
#endif

#ifndef STADIA_DEBUG_CONSOLE
#define STADIA_DEBUG_CONSOLE 1
#endif

extern uint32_t _estack;
extern uint32_t __bss_start__;
extern uint32_t __bss_end__;
#if STADIA_NOR
extern uint32_t __data_load_start__;
extern uint32_t __data_start__;
extern uint32_t __data_end__;
extern uint32_t __ivt;
#endif

__attribute__((used)) void *memset(void *dst, int c, size_t n) {
    uint8_t *p = (uint8_t *)dst;
    while (n--) {
        *p++ = (uint8_t)c;
    }
    return dst;
}

void Reset_Handler(void);
static void app_entry(void);
static void Default_Handler(void) {
    while (1) {
    }
}

typedef struct __attribute__((packed)) {
    uint32_t header;
    uint32_t entry;
    uint32_t reserved1;
    uint32_t dcd;
    uint32_t boot_data;
    uint32_t self;
    uint32_t csf;
    uint32_t reserved2;
} hab_ivt_t;

typedef struct __attribute__((packed)) {
    uint32_t start;
    uint32_t length;
    uint32_t plugin;
} hab_boot_data_t;

extern const hab_ivt_t ivt;
extern const hab_boot_data_t boot_data;

#if STADIA_NOR
/* The bootloader reads this fixed descriptor before selecting an application
 * slot. It is metadata, not an HAB signature; FIELD_RETURN is required for the
 * unsigned development image. */
typedef struct __attribute__((packed)) {
    uint32_t magic, version, size, type, flash_size, build_number;
    uint8_t reserved[0xe4];
    uint32_t footer;
} stadia_build_info_t;

__attribute__((section(".buildinfo"), used)) const stadia_build_info_t build_info = {
    0x747315a2u, 1u, 0x100u, 2u, 0x01000000u, 337784u, {0}, 0x4786cd88u};
#endif

/* Cortex-M7 vector table: DTCM for RAM images, slot base for NOR images. */
__attribute__((section(".vectors"), used)) const uint32_t vectors[] = {
    (uint32_t)&_estack,
    (uint32_t)Reset_Handler,
    (uint32_t)Default_Handler, /* NMI */
    (uint32_t)Default_Handler, /* HardFault */
    (uint32_t)Default_Handler, /* MemManage */
    (uint32_t)Default_Handler, /* BusFault */
    (uint32_t)Default_Handler, /* UsageFault */
#if STADIA_NOR
    [7] = (uint32_t)&ivt,
#endif
#if STADIA_XBOX_A2DP
    [8 ... 71] = (uint32_t)Default_Handler,
    [72] = (uint32_t)SAI1_Audio_IRQHandler,
    [73 ... 255] = (uint32_t)Default_Handler,
#else
    [8 ... 255] = (uint32_t)Default_Handler,
#endif
};

__attribute__((section(".ivt"), used)) const hab_ivt_t ivt = {
    .header = 0x412000D1u,
#if STADIA_NOR
    /* Bruce IVT entry is the vector-table base; the vector's reset word
     * points to Reset_Handler at slot+0x500. */
    .entry = 0x60040000u,
#else
    .entry = 0x20000000u, /* vector table base */
#endif
    .reserved1 = 0u,
    .dcd = 0u,
#if STADIA_NOR
    .boot_data = (uint32_t)&boot_data,
    .self = (uint32_t)&ivt,
#else
    .boot_data = 0x20000420u,
    .self = 0x20000400u,
#endif
    /* The final image builder supplies the Bruce CSF block at +0xff030. */
    .csf = 0x6013f030u,
    .reserved2 = 0u,
};

__attribute__((section(".boot_data"), used)) const hab_boot_data_t boot_data = {
#if STADIA_NOR
    .start = 0x60040000u,
    .length = 0x007c0000u,
#else
    .start = 0x20000000u,
    .length = STADIA_BLE_PROFILE ? 0x0001e000u : (STADIA_XBOX_A2DP ? 0x0001b000u : 0x00018000u),
#endif
    .plugin = 0u,
};

/* Diagnostic status block placed at fixed DTCM address 0x2001C000 */
typedef struct {
    volatile uint32_t magic;            /* 0x53544144 = "STAD" */
    volatile uint32_t version;          /* 3 */
    volatile uint32_t digprog;          /* USB_ANALOG_DIGPROG (0x400D8260) */
    volatile uint32_t ocotp_cfg5;       /* OCOTP->CFG5 (0x401F4460) */
    volatile uint32_t ticks;            /* Heartbeat counter */
    volatile uint32_t gpio_psr[4];      /* Live GPIO1..4 PSR snapshots */
    volatile uint32_t bt_hci_ok;        /* 1 if BCM43458F returned HCI_Reset CC (04 0E) */
    volatile uint32_t bt_hci_rx_len;    /* Bytes received on LPUART3 after HCI_Reset */
    volatile uint32_t bt_hci_rx0;       /* First 4 RX bytes (LE) */
    volatile uint32_t bt_hci_rx1;       /* Next 4 RX bytes (LE) */
    volatile uint32_t bt_uart_baud_reg; /* LPUART3_BAUD programmed value */
} diag_status_t;

#define DIAG_STATUS ((diag_status_t *)(STADIA_BLE_PROFILE ? 0x20212000u : 0x2001C000u))

#define REG32(addr) (*(volatile uint32_t *)(addr))
#define REG16(addr) (*(volatile uint16_t *)(addr))

/* Freestanding build: the compiler may synthesise a memcpy call for struct
 * copies.  Provide one so no libc is required. */
__attribute__((used, optimize("no-tree-loop-distribute-patterns"))) void *
memcpy(void *dst, const void *src, size_t n) {
    uint8_t *d = (uint8_t *)dst;
    const uint8_t *s = (const uint8_t *)src;
    while (n--)
        *d++ = *s++;
    return dst;
}

/* Watchdogs */
#define WDOG1_WCR REG16(0x400B8000u)
#define WDOG1_WSR REG16(0x400B8002u)
#define WDOG2_WCR REG16(0x400D0000u)
#define WDOG2_WSR REG16(0x400D0002u)
#define RTWDOG_CS REG32(0x400BC000u)
#define RTWDOG_CNT REG32(0x400BC004u)
#define RTWDOG_TOVAL REG32(0x400BC008u)
#define RTWDOG_WIN REG32(0x400BC00Cu)

/* SRC reset status: sticky, write-1-to-clear.  Bit 0 = power-on, 1 = lockup or
 * SYSRESETREQ, 4 = WDOG1/2, 7 = WDOG3/RTWDOG. */
#define SRC_SRSR REG32(0x400F8008u)

/* Runtime watchdog (RTWDOG): LPO 32.768 kHz / 256 = 128 Hz, TOVAL 1024
 * is an 8 s window. Longest legitimate blocks are far inside it: HCD
 * download and codec waits kick from their bounded poll loops, NVM
 * erase/program is tens of ms, profile-switch delays ~12M cycles.
 * STOP/WAIT/DBG stay clear so sleep suspend never trips it; sleep and
 * power-off also disable it explicitly. A fault counter in the SNVS
 * domain stops re-arming after three fault resets in a row, so a
 * watchdog-triggered boot loop degrades to running without it instead
 * of resetting forever; 60 s of stable loop clears the counter. */
#define SNVS_LPGPR2 REG32(0x400D4108u)
#define WDOG_FAULT_MAGIC 0x464C5400u /* "FLT" + count in the low byte */
static uint8_t g_wdog_enabled;
static uint8_t g_wdog_faults;

static void watchdog_kick(void) {
    if (g_wdog_enabled)
        RTWDOG_CNT = 0xB480A602u; /* 32-bit refresh sequence (CMD32EN) */
}

static void rtwdog_unlock(void) {
    RTWDOG_CNT = 0xD928C520u;
    for (uint32_t i = 0u; i < 100000u && !(RTWDOG_CS & (1u << 11)); ++i) {
    } /* ULK */
}

static void watchdog_disable(void) {
    g_wdog_enabled = 0u;
    rtwdog_unlock();
    RTWDOG_TOVAL = 0xFFFFu;
    /* UPDATE | CLK=LPO | PRES=/256 | CMD32EN, EN clear. */
    RTWDOG_CS = (1u << 5) | (1u << 8) | (1u << 12) | (1u << 13);
}

static void watchdog_enable(void) {
#if STADIA_NOR_SMOKE || STADIA_NOR_TRACE
    return; /* diagnostic builds report faults instead of resetting */
#else
    if (g_wdog_faults >= 3u)
        return;
    rtwdog_unlock();
    RTWDOG_TOVAL = 1024u; /* 8 s at 128 Hz */
    RTWDOG_WIN = 0u;
    /* UPDATE | EN | CLK=LPO | PRES=/256 | CMD32EN. */
    RTWDOG_CS = (1u << 5) | (1u << 7) | (1u << 8) | (1u << 12) | (1u << 13);
    for (uint32_t i = 0u; i < 100000u && !(RTWDOG_CS & (1u << 10)); ++i) {
    } /* RCS */
    g_wdog_enabled = (uint8_t)((RTWDOG_CS & (1u << 7)) != 0u);
    watchdog_kick();
#endif
}

/* Read and clear the reset cause once at boot; count fault resets. */
static void watchdog_boot_account(void) {
#if STADIA_NOR_SMOKE || STADIA_NOR_TRACE
    return;
#else
    uint32_t srsr = SRC_SRSR & 0x1FFu;
    SRC_SRSR = 0x1FFu;
    uint32_t saved = SNVS_LPGPR2;
    uint32_t faults = (saved & 0xFFFFFF00u) == WDOG_FAULT_MAGIC ? (saved & 0xFFu) : 0u;
    if (srsr & ((1u << 7) | (1u << 1))) /* RTWDOG, or lockup/SYSRESETREQ fault */
        faults++;
    else if (srsr & ((1u << 0) | (1u << 3))) /* power-on: fresh start */
        faults = 0u;
    if (faults > 255u)
        faults = 255u;
    g_wdog_faults = (uint8_t)faults;
    SNVS_LPGPR2 = WDOG_FAULT_MAGIC | faults;
#endif
}

static void watchdog_stable(void) {
    if (g_wdog_faults) {
        g_wdog_faults = 0u;
        SNVS_LPGPR2 = WDOG_FAULT_MAGIC;
    }
}

/* CCM clock gating, dividers, and low-power control */
#define CCM_CCR REG32(0x400FC000u)
#define CCM_CBCDR REG32(0x400FC014u)
#define CCM_CBCMR REG32(0x400FC018u)
#define CCM_CSCDR1 REG32(0x400FC024u)
#define CCM_CDHIPR REG32(0x400FC048u)
#define CCM_CLPCR REG32(0x400FC054u)
#define CCM_CCGR0 REG32(0x400FC068u)
#define CCM_CCGR1 REG32(0x400FC06Cu)
#define CCM_CCGR2 REG32(0x400FC070u)
#define CCM_CCGR3 REG32(0x400FC074u)
#define CCM_CCGR4 REG32(0x400FC078u)
#define CCM_CCGR5 REG32(0x400FC07Cu)
#define CCM_CCGR6 REG32(0x400FC080u)

/* CCM_ANALOG / PMU / XTALOSC24M / DCDC / GPC for low-power suspend with DTCM retention */
#define CCM_ANALOG_BASE 0x400D8000u
#define CCM_ANALOG_PLL_ARM REG32(CCM_ANALOG_BASE + 0x000u)
#define CCM_ANALOG_PLL_USB1 REG32(CCM_ANALOG_BASE + 0x010u)
#define CCM_ANALOG_PLL_USB2 REG32(CCM_ANALOG_BASE + 0x020u)
#define CCM_ANALOG_PLL_SYS REG32(CCM_ANALOG_BASE + 0x030u)
#define CCM_ANALOG_PLL_AUD REG32(CCM_ANALOG_BASE + 0x070u)
#define CCM_ANALOG_PLL_VID REG32(CCM_ANALOG_BASE + 0x0A0u)
#define CCM_ANALOG_PLL_ENET REG32(CCM_ANALOG_BASE + 0x0E0u)
#define CCM_ANALOG_PFD_480 REG32(CCM_ANALOG_BASE + 0x0F0u)
#define CCM_ANALOG_PFD_528 REG32(CCM_ANALOG_BASE + 0x100u)
#define PMU_REG_1P1 REG32(CCM_ANALOG_BASE + 0x110u)
#define PMU_REG_1P1_SET REG32(CCM_ANALOG_BASE + 0x114u)
#define PMU_REG_1P1_CLR REG32(CCM_ANALOG_BASE + 0x118u)
#define PMU_REG_2P5 REG32(CCM_ANALOG_BASE + 0x130u)
#define PMU_REG_2P5_SET REG32(CCM_ANALOG_BASE + 0x134u)
#define PMU_REG_2P5_CLR REG32(CCM_ANALOG_BASE + 0x138u)
#define PMU_REG_CORE_SET REG32(CCM_ANALOG_BASE + 0x144u)
#define PMU_REG_CORE_CLR REG32(CCM_ANALOG_BASE + 0x148u)
#define PMU_MISC0 REG32(CCM_ANALOG_BASE + 0x150u)
#define PMU_MISC0_SET REG32(CCM_ANALOG_BASE + 0x154u)
#define PMU_MISC0_CLR REG32(CCM_ANALOG_BASE + 0x158u)
#define XTALOSC24M_LP REG32(CCM_ANALOG_BASE + 0x270u)
#define XTALOSC24M_LP_SET REG32(CCM_ANALOG_BASE + 0x274u)
#define XTALOSC24M_LP_CLR REG32(CCM_ANALOG_BASE + 0x278u)
#define DCDC_REG0 REG32(0x40080000u)
#define DCDC_REG1 REG32(0x40080004u)
#define DCDC_REG2 REG32(0x40080008u)
#define DCDC_REG3 REG32(0x4008000Cu)
#define GPC_CNTR REG32(0x400F4000u)
#define GPC_IMR1 REG32(0x400F4008u)
#define GPC_IMR2 REG32(0x400F400Cu)
#define GPC_IMR3 REG32(0x400F4010u)
#define GPC_IMR4 REG32(0x400F4014u)
#define PGC_MEGA_CTRL REG32(0x400F4220u)
#define PGC_CPU_CTRL REG32(0x400F42A0u)

/* ARM Cortex-M7 SCB & NVIC (IRQ 82 = GPIO2_Combined_0_15_IRQn -> bank 2, bit 18) */
#define SCB_SCR REG32(0xE000ED10u)
#define NVIC_ISER2 REG32(0xE000E108u)
#define NVIC_ICER2 REG32(0xE000E188u)
#define NVIC_ICPR2 REG32(0xE000E288u)

/* IOMUXC_GPR GPIO1..4 vs fast GPIO6..9 routing */
#define IOMUXC_GPR_GPR(idx) REG32(0x400AC068u + ((idx) * 4u))

/* GPIO1..4 bases and register accessors */
#define GPIO1_BASE 0x401B8000u
#define GPIO2_BASE 0x401BC000u
#define GPIO3_BASE 0x401C0000u
#define GPIO4_BASE 0x401C4000u

#define GPIO_DR(b) REG32((b) + 0x00u)
#define GPIO_GDIR(b) REG32((b) + 0x04u)
#define GPIO_PSR(b) REG32((b) + 0x08u)
#define GPIO_ICR1(b) REG32((b) + 0x0Cu)
#define GPIO_IMR(b) REG32((b) + 0x14u)
#define GPIO_ISR(b) REG32((b) + 0x18u)
#define GPIO_EDGE_SEL(b) REG32((b) + 0x1Cu)

/* LPUART3 for BCM43458F Bluetooth HCI */
#define LPUART3_BASE 0x4018C000u
#define LPUART_GLOBAL(b) REG32((b) + 0x08u)
#define LPUART_BAUD(b) REG32((b) + 0x10u)
#define LPUART_STAT(b) REG32((b) + 0x14u)
#define LPUART_CTRL(b) REG32((b) + 0x18u)
#define LPUART_DATA(b) REG32((b) + 0x1Cu)
#define LPUART_MODIR(b) REG32((b) + 0x24u)
#define LPUART_FIFO(b) REG32((b) + 0x28u)

/* ADC1/ADC2 for analog sticks and triggers */
#define ADC1_BASE 0x400C4000u
#define ADC2_BASE 0x400C8000u
#define ADC_HC0(b) REG32((b) + 0x00u)
#define ADC_HS(b) REG32((b) + 0x20u)
#define ADC_R0(b) REG32((b) + 0x24u)
#define ADC_CFG(b) REG32((b) + 0x44u)
#define ADC_GC(b) REG32((b) + 0x48u)
#define ADC_GS(b) REG32((b) + 0x4Cu)

/* LPI2C register offsets */
#define LPI2C_MCR(b) REG32((b) + 0x10u)
#define LPI2C_MSR(b) REG32((b) + 0x14u)
#define LPI2C_MCFGR1(b) REG32((b) + 0x24u)
#define LPI2C_MCCR0(b) REG32((b) + 0x48u)
#define LPI2C_MFCR(b) REG32((b) + 0x58u)
#define LPI2C_MTDR(b) REG32((b) + 0x60u)
#define LPI2C_MRDR(b) REG32((b) + 0x70u)

#define LPI2C1_BASE 0x403F0000u
#define LPI2C2_BASE 0x403F4000u
#define LPI2C3_BASE 0x403F8000u
#define LPI2C4_BASE 0x403FC000u

/* FlexPWM4 for Left (SM2 Ch A / GPIO_B1_14) & Right (SM3 Ch A / GPIO_B1_15) haptics
 * and XBARA1 (0x403BC000) to tie active-LOW FLEXPWM4_FAULT0..3 to LOGIC_HIGH.
 * PRSC=6 (/64) @ 132 MHz IPG_CLK -> 2.0625 MHz; VAL1=69 -> ~29.9 kHz (matches stock). */
#define PWM4_BASE 0x403E8000u
#define XBARA1_BASE 0x403BC000u
#define PWM4_PERIOD_VAL1 69u

static void delay_cycles(volatile uint32_t n) {
    while (n--) {
        __asm__ volatile("nop");
    }
}

/* GPT1: 24 MHz crystal / 24 = 1 MHz, polled, no interrupt/vector changes.
 * Register/clock fields follow NXP fsl_gpt and RT1062 fsl_clock.h. */
#define UX_GPT_CR REG32(0x401EC000u)
#define UX_GPT_PR REG32(0x401EC004u)
#define UX_GPT_SR REG32(0x401EC008u)
#define UX_GPT_IR REG32(0x401EC00Cu)
#define UX_GPT_CNT REG32(0x401EC024u)
static uint8_t g_ux_timer_ready = 0u;
static assistant_ui_t g_assistant_ui;

/* Cable-first UX.
 *
 * "USB input" means a real host enumerated us (g_usb_cfg != 0).  A charger
 * applies VBUS but never configures the device, so it is not an input: the
 * radio session keeps running and unplugging just continues on battery.
 *
 * A session that *booted* on a real host is cable-only: no radio boot, steady
 * LED, and pulling the cable powers the controller down. */
static uint8_t g_usb_powered_mode = 0u;   /* booted on a real USB host */
static uint8_t g_wired_input = 0u;        /* a host is configuring us now */
static uint16_t g_usb_input_missing = 0u; /* debounce for input loss */
static uint8_t g_radio_muted = 0u;        /* USB input owns the controller */
static uint16_t g_usb_holdoff = 0u;       /* ignore unplug detection (USB re-init) */

static int ux_timer_init(void) {
    CCM_CCGR1 |= (3u << 20) | (3u << 22); /* GPT1 bus + serial clocks */
    UX_GPT_CR = 0u;
    UX_GPT_CR = 1u << 15;
    for (uint32_t n = 0u; n < 1000000u && (UX_GPT_CR & (1u << 15)); ++n) {
    }
    if (UX_GPT_CR & (1u << 15))
        return 0;
    UX_GPT_PR = 23u; /* oscillator predivider /1, common prescaler /24 */
    UX_GPT_IR = 0u;
    UX_GPT_SR = 0x3fu;
    UX_GPT_CR = (5u << 6) | (1u << 10) | (1u << 9) | (1u << 3) | (1u << 1) | 1u;
    uint32_t before = UX_GPT_CNT;
    delay_cycles(20000u);
    return UX_GPT_CNT != before;
}

static uint32_t ux_now_us(void) {
    return g_ux_timer_ready ? UX_GPT_CNT : 0u;
}
static void ux_rearm_from_buttons(void) {
    uint32_t active = ~GPIO_PSR(GPIO2_BASE);
    assistant_ui_rearm(&g_assistant_ui, ux_now_us(), (active & (1u << 14)) != 0u,
                       (uint8_t)(active & 15u));
    if (!g_ux_timer_ready)
        g_assistant_ui.consume_inputs = 0u; /* Keep gamepad usable if GPT failed. */
}

static void lpi2c_init(uint32_t base) {
    LPI2C_MCR(base) = (1u << 1); /* RST */
    delay_cycles(1000u);
    LPI2C_MCR(base) = 0u;
    LPI2C_MCFGR1(base) = 1u; /* PRESCALE=/2 -> ~50-300 kHz across 10-60 MHz root */
    LPI2C_MCCR0(base) = (0x0Au << 24) | (0x14u << 16) | (0x28u << 8) | 0x38u;
    LPI2C_MFCR(base) = 0u;
    LPI2C_MCR(base) = 1u; /* MEN */
}

static int lpi2c_wait_tx(uint32_t base) {
    for (uint32_t i = 0; i < 100000u; ++i) {
        uint32_t msr = LPI2C_MSR(base);
        if (msr & (1u << 10)) { /* NDF */
            return -1;
        }
        if (msr & (1u << 0)) { /* TDF */
            return 0;
        }
    }
    return -1;
}

static int lpi2c_write_reg(uint32_t base, uint8_t addr7, uint8_t reg, uint8_t val) {
    LPI2C_MSR(base) = 0x7F00u; /* clear status flags */
    if (lpi2c_wait_tx(base) < 0)
        return -1;
    LPI2C_MTDR(base) = 0x400u | ((uint32_t)addr7 << 1); /* START + W */
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = reg;
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = val;
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = 0x200u; /* STOP */
    for (uint32_t i = 0; i < 100000u; ++i) {
        uint32_t msr = LPI2C_MSR(base);
        if (msr & (1u << 10))
            return -1;
        if (msr & (1u << 9))
            return 0; /* SDF */
    }
    return -1;
stop_err:
    LPI2C_MTDR(base) = 0x200u;
    delay_cycles(5000u);
    return -1;
}

static void lpi2c_recover(uint32_t base) {
    LPI2C_MCR(base) |= (1u << 8) | (1u << 9); /* RTF | RRF */
    LPI2C_MSR(base) = 0x7F00u;
}

static int lpi2c_wait_stop(uint32_t base) {
    for (uint32_t i = 0; i < 100000u; ++i) {
        uint32_t msr = LPI2C_MSR(base);
        if (msr & (1u << 10)) { /* NDF */
            lpi2c_recover(base);
            return -1;
        }
        if (msr & (1u << 9)) { /* SDF */
            return 0;
        }
    }
    lpi2c_recover(base);
    return -1;
}

static int lpi2c_read_reg(uint32_t base, uint8_t addr7, uint8_t reg, uint8_t *out) {
    lpi2c_recover(base);
    if (lpi2c_wait_tx(base) < 0)
        return -1;
    LPI2C_MTDR(base) = 0x400u | ((uint32_t)addr7 << 1);
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = reg;
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = 0x400u | ((uint32_t)addr7 << 1) | 1u;
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = 0x100u; /* RX 1 byte */
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = 0x200u; /* STOP */
    for (uint32_t i = 0; i < 100000u; ++i) {
        uint32_t msr = LPI2C_MSR(base);
        if (msr & (1u << 10))
            goto stop_err;
        uint32_t mrdr = LPI2C_MRDR(base);
        if ((mrdr & (1u << 14)) == 0u) {
            *out = (uint8_t)(mrdr & 0xFFu);
            (void)lpi2c_wait_stop(base);
            return 0;
        }
    }
stop_err:
    LPI2C_MTDR(base) = 0x200u;
    delay_cycles(5000u);
    lpi2c_recover(base);
    return -1;
}

static int lpi2c_read_u16_le(uint32_t base, uint8_t addr7, uint8_t reg, uint16_t *out) {
    lpi2c_recover(base);
    if (lpi2c_wait_tx(base) < 0)
        return -1;
    LPI2C_MTDR(base) = 0x400u | ((uint32_t)addr7 << 1);
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = reg;
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = 0x400u | ((uint32_t)addr7 << 1) | 1u;
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = 0x101u; /* RX 2 bytes */
    if (lpi2c_wait_tx(base) < 0)
        goto stop_err;
    LPI2C_MTDR(base) = 0x200u; /* STOP */
    uint8_t b[2] = {0u, 0u};
    for (uint32_t idx = 0u; idx < 2u; ++idx) {
        int got = 0;
        for (uint32_t i = 0u; i < 100000u; ++i) {
            uint32_t msr = LPI2C_MSR(base);
            if (msr & (1u << 10))
                goto stop_err;
            uint32_t mrdr = LPI2C_MRDR(base);
            if ((mrdr & (1u << 14)) == 0u) {
                b[idx] = (uint8_t)(mrdr & 0xFFu);
                got = 1;
                break;
            }
        }
        if (!got)
            goto stop_err;
    }
    (void)lpi2c_wait_stop(base);
    *out = (uint16_t)b[0] | ((uint16_t)b[1] << 8);
    return 0;
stop_err:
    LPI2C_MTDR(base) = 0x200u;
    delay_cycles(5000u);
    lpi2c_recover(base);
    return -1;
}

#if STADIA_XBOX_AUDIO_PROBE
#include "audio_probe_i2c.h"
#endif
#if STADIA_XBOX_AUDIO_TONE || STADIA_XBOX_A2DP
#include "audio_tone_i2c.h"
#include "audio_tone_hw.h"
#endif

typedef struct {
    uint32_t base;
    uint32_t mux_scl;
    uint32_t mux_sda;
    uint32_t mux_val;
    uint32_t pad_scl;
    uint32_t pad_sda;
    uint32_t sel_scl;
    uint32_t sel_sda;
    uint32_t sel_val;
} lpi2c_pins_t;

static const lpi2c_pins_t k_i2c_candidates[] = {
    /* LPI2C1: GPIO_AD_B1_00 (SCL) / GPIO_AD_B1_01 (SDA) */
    {LPI2C1_BASE, 0x401F80FCu, 0x401F8100u, 0x13u, 0x401F82ECu, 0x401F82F0u, 0x401F84CCu,
     0x401F84D0u, 1u},
    /* LPI2C2: GPIO_B0_04 (SCL) / GPIO_B0_05 (SDA) */
    {LPI2C2_BASE, 0x401F814Cu, 0x401F8150u, 0x12u, 0x401F833Cu, 0x401F8340u, 0x401F84D4u,
     0x401F84D8u, 1u},
    /* LPI2C3: GPIO_AD_B1_07 (SCL) / GPIO_AD_B1_06 (SDA) */
    {LPI2C3_BASE, 0x401F8118u, 0x401F8114u, 0x11u, 0x401F8308u, 0x401F8304u, 0x401F84DCu,
     0x401F84E0u, 1u},
    /* LPI2C4: GPIO_AD_B0_12 (SCL) / GPIO_AD_B0_13 (SDA) */
    {LPI2C4_BASE, 0x401F80ECu, 0x401F80F0u, 0x10u, 0x401F82DCu, 0x401F82E0u, 0x401F84E4u,
     0x401F84E8u, 1u},
};

static void i2c_ensure_bus(uint32_t idx) {
    const lpi2c_pins_t *p = &k_i2c_candidates[idx];
    REG32(p->mux_scl) = p->mux_val;
    REG32(p->mux_sda) = p->mux_val;
    REG32(p->pad_scl) = 0xD8B0u;
    REG32(p->pad_sda) = 0xD8B0u;
    REG32(p->sel_scl) = p->sel_val;
    REG32(p->sel_sda) = p->sel_val;
    lpi2c_init(p->base);
}

static int probe_lp5562(uint32_t *out_base, uint8_t *out_addr) {
    for (uint32_t c = 0; c < sizeof(k_i2c_candidates) / sizeof(k_i2c_candidates[0]); ++c) {
        const lpi2c_pins_t *p = &k_i2c_candidates[c];
        REG32(p->mux_scl) = p->mux_val;
        REG32(p->mux_sda) = p->mux_val;
        REG32(p->pad_scl) = 0xD8B0u;
        REG32(p->pad_sda) = 0xD8B0u;
        REG32(p->sel_scl) = p->sel_val;
        REG32(p->sel_sda) = p->sel_val;
        lpi2c_init(p->base);
        for (uint8_t addr = 0x30u; addr <= 0x33u; ++addr) {
            if (lpi2c_write_reg(p->base, addr, 0x0Du, 0xFFu) == 0) {
                delay_cycles(50000u);
                lpi2c_write_reg(p->base, addr, 0x00u, 0x40u); /* ChipEnable */
                lpi2c_write_reg(p->base, addr, 0x08u, 0x01u); /* InternalClock */
                lpi2c_write_reg(p->base, addr, 0x70u, 0x00u); /* LED_MAP direct PWM */
                lpi2c_write_reg(p->base, addr, 0x05u, 0xFFu); /* B_CURRENT */
                lpi2c_write_reg(p->base, addr, 0x06u, 0xFFu); /* G_CURRENT */
                lpi2c_write_reg(p->base, addr, 0x07u, 0xFFu); /* R_CURRENT */
                lpi2c_write_reg(p->base, addr, 0x0Fu, 0xFFu); /* W_CURRENT */
                *out_base = p->base;
                *out_addr = addr;
                return 0;
            }
        }
    }
    return -1;
}

static const uint32_t k_gpio_bases[4] = {
    GPIO1_BASE,
    GPIO2_BASE,
    GPIO3_BASE,
    GPIO4_BASE,
};

typedef struct {
    uint32_t mux_reg;
    uint32_t pad_reg;
    uint8_t port_idx; /* 0=GPIO1 .. 3=GPIO4 */
    uint8_t pin;
} gpio_pin_cfg_t;

#define BTN_MASK_GPIO1 ((1u << 0) | (1u << 2)) /* L3, R3 */
#define BTN_MASK_GPIO2                                                                             \
    0x0000F80Fu /* A,B,X,Y (0..3) + Stadia,Options,Menu,Assistant,Capture (11..15) */
#define BTN_MASK_GPIO3 0x0000000Fu /* D-Pad Up, Down, Left, Right (0..3) */
#define BTN_MASK_GPIO4 0x00000003u /* L1, R1 (0..1) */

/* 17 button GPIOs from slot_a_bruce.bin pinmux table (idx 0..16 @ 0x60102920)
 * cross-checked with 0x60070744..0x60070a56 HID parsers */
static const gpio_pin_cfg_t k_button_pins[] = {
    {0x401F81D4u, 0x401F83C4u, 2u, 0u},  /* idx 0:  GPIO_SD_B1_00 / GPIO3_00 (D-Pad Up) */
    {0x401F81D8u, 0x401F83C8u, 2u, 1u},  /* idx 1:  GPIO_SD_B1_01 / GPIO3_01 (D-Pad Down) */
    {0x401F81DCu, 0x401F83CCu, 2u, 2u},  /* idx 2:  GPIO_SD_B1_02 / GPIO3_02 (D-Pad Left) */
    {0x401F81E0u, 0x401F83D0u, 2u, 3u},  /* idx 3:  GPIO_SD_B1_03 / GPIO3_03 (D-Pad Right) */
    {0x401F813Cu, 0x401F832Cu, 1u, 0u},  /* idx 4:  GPIO_B0_00    / GPIO2_00 (A) */
    {0x401F8140u, 0x401F8330u, 1u, 1u},  /* idx 5:  GPIO_B0_01    / GPIO2_01 (B) */
    {0x401F8144u, 0x401F8334u, 1u, 2u},  /* idx 6:  GPIO_B0_02    / GPIO2_02 (X) */
    {0x401F8148u, 0x401F8338u, 1u, 3u},  /* idx 7:  GPIO_B0_03    / GPIO2_03 (Y) */
    {0x401F8168u, 0x401F8358u, 1u, 11u}, /* idx 8:  GPIO_B0_11    / GPIO2_11 (Stadia) */
    {0x401F816Cu, 0x401F835Cu, 1u, 12u}, /* idx 9:  GPIO_B0_12    / GPIO2_12 (Options) */
    {0x401F8170u, 0x401F8360u, 1u, 13u}, /* idx 10: GPIO_B0_13    / GPIO2_13 (Menu) */
    {0x401F8174u, 0x401F8364u, 1u, 14u}, /* idx 11: GPIO_B0_14    / GPIO2_14 (Assistant) */
    {0x401F8178u, 0x401F8368u, 1u, 15u}, /* idx 12: GPIO_B0_15    / GPIO2_15 (Capture) */
    {0x401F80BCu, 0x401F82ACu, 0u, 0u},  /* idx 13: GPIO_AD_B0_00 / GPIO1_00 (L3) */
    {0x401F80C4u, 0x401F82B4u, 0u, 2u},  /* idx 14: GPIO_AD_B0_02 / GPIO1_02 (R3) */
    {0x401F8014u, 0x401F8204u, 3u, 0u},  /* idx 15: GPIO_EMC_00   / GPIO4_00 (L1) */
    {0x401F8018u, 0x401F8208u, 3u, 1u},  /* idx 16: GPIO_EMC_01   / GPIO4_01 (R1) */
};

static void configure_button_gpios(uint32_t idle_psr[4]) {
    for (uint32_t i = 0; i < sizeof(k_button_pins) / sizeof(k_button_pins[0]); ++i) {
        const gpio_pin_cfg_t *p = &k_button_pins[i];
        uint32_t mask = 1u << p->pin;
        REG32(p->mux_reg) = 5u;      /* ALT5: GPIO */
        REG32(p->pad_reg) = 0xF0B0u; /* Pull-up enabled input */
        IOMUXC_GPR_GPR(p->port_idx) &= ~mask;
        GPIO_GDIR(k_gpio_bases[p->port_idx]) &= ~mask;
    }
    /* Allow RC-filtered button lines to charge before sampling idle high state */
    delay_cycles(2000000u);
    for (uint32_t g = 0; g < 4u; ++g) {
        idle_psr[g] = GPIO_PSR(k_gpio_bases[g]);
    }
}


/* Last good sample per channel (ADC1 0..31, ADC2 32..63). A timed-out
 * conversion returns it instead of 0, which reads as a fully deflected
 * stick/trigger; before the first good sample that is mid-scale. */
static uint16_t g_adc_last[64];
static uint64_t g_adc_valid;

static uint16_t adc_read_ch(uint32_t base, uint8_t ch) {
    unsigned slot = (base == ADC2_BASE ? 32u : 0u) + (ch & 0x1Fu);
    ADC_HC0(base) = (uint32_t)(ch & 0x1Fu);
    for (uint32_t i = 0u; i < 100000u; ++i) {
        if (ADC_HS(base) & 1u) {
            g_adc_last[slot] = (uint16_t)(ADC_R0(base) & 0x0FFFu);
            g_adc_valid |= 1ull << slot;
            return g_adc_last[slot];
        }
    }
    return (g_adc_valid & (1ull << slot)) ? g_adc_last[slot] : 2048u;
}

static uint16_t adc_read_avg(uint32_t base, uint8_t ch) {
    (void)adc_read_ch(base, ch); /* Discard first conversion after mux switch */
    uint32_t sum = 0u;
    for (uint32_t s = 0u; s < 8u; ++s) {
        sum += adc_read_ch(base, ch);
    }
    return (uint16_t)(sum >> 3);
}

static void adc_cal_unit(uint32_t base) {
    ADC_CFG(base) = 0x0358u;  /* 12-bit, IPG/4, long sample time */
    ADC_GS(base) = 2u;        /* Clear CALF */
    ADC_GC(base) = (1u << 7); /* CAL */
    for (uint32_t i = 0u; i < 100000u; ++i) {
        if ((ADC_GC(base) & (1u << 7)) == 0u) {
            break;
        }
    }
    (void)ADC_R0(base);
    ADC_GC(base) = 0u;
}

static const uint8_t k_stick_channels[6] = {
    9u,  /* ADC1_IN9  (GPIO_AD_B1_04): RX */
    10u, /* ADC1_IN10 (GPIO_AD_B1_05): RY */
    11u, /* ADC1_IN11 (GPIO_AD_B1_06): LX */
    12u, /* ADC1_IN12 (GPIO_AD_B1_07): LY */
    8u,  /* ADC1_IN8  (GPIO_AD_B1_03): R2 */
    13u, /* ADC1_IN13 (GPIO_AD_B1_08): L2 */
};

static void adc1_init_sticks(uint16_t idle_sticks[6]) {
    /* Enable L2/R2 Hall sensors via active-LOW GPIO2_10 (GPIO_B0_10) */
    IOMUXC_GPR_GPR(1) &= ~(1u << 10);
    REG32(0x401F8164u) = 5u;
    GPIO_DR(GPIO2_BASE) &= ~(1u << 10);
    GPIO_GDIR(GPIO2_BASE) |= (1u << 10);

    /* Configure GPIO_AD_B1_03..08 (GPIO1_19..24) as hi-Z analog inputs */
    IOMUXC_GPR_GPR(0) &= ~(0x3Fu << 19);
    GPIO_GDIR(GPIO1_BASE) &= ~(0x3Fu << 19);
    for (uint32_t i = 0u; i < 6u; ++i) {
        REG32(0x401F8108u + (i * 4u)) = 5u;
        REG32(0x401F82F8u + (i * 4u)) = 0x0000u;
    }
    delay_cycles(5000000u);

    adc_cal_unit(ADC1_BASE);

    for (uint32_t i = 0u; i < 6u; ++i) {
        (void)adc_read_avg(ADC1_BASE, k_stick_channels[i]);
        idle_sticks[i] = adc_read_avg(ADC1_BASE, k_stick_channels[i]);
    }
    /* Guard against booting with L2/R2 held down (normal idle ~1730-1750) */
    if (idle_sticks[4] < 1500u)
        idle_sticks[4] = 1745u;
    if (idle_sticks[5] < 1500u)
        idle_sticks[5] = 1735u;
}

/* Haptics: FlexPWM4 SM2 Ch A (GPIO_B1_14) + GPIO2_16 (Left),
 *          FlexPWM4 SM3 Ch A (GPIO_B1_15) + GPIO2_17 (Right).
 * GPIO2_16 / GPIO2_17 are active-LOW motor driver enables (0=ON, 1=OFF). */
/* g_rumble_l/g_rumble_r are defined in host_log.h (see there). */
static uint32_t g_rumble_wdog = 0u;
/* Rumble adaptation state (rumble_adapt.h): classic host rumble and
 * DualSense PCM haptics are separate sources folded together, then run
 * through the per-motor ERM envelope (kick/stretch). */
static rumble_env_t g_rumble_env[2];
static uint8_t g_rumble_classic[2], g_rumble_haptic[2];

static void haptics_gpio_safe_off(void) {
    /* Force active-LOW enables HIGH (disabled) BEFORE enabling output drivers */
    IOMUXC_GPR_GPR(1) &= ~((1u << 16) | (1u << 17));
    REG32(0x401F817Cu) = 5u; /* GPIO_B1_00 -> GPIO2_16 (Left EN) */
    REG32(0x401F836Cu) = 0x10B0u;
    REG32(0x401F8180u) = 5u; /* GPIO_B1_01 -> GPIO2_17 (Right EN) */
    REG32(0x401F8370u) = 0x10B0u;
    GPIO_DR(GPIO2_BASE) |= (1u << 16) | (1u << 17);
    GPIO_GDIR(GPIO2_BASE) |= (1u << 16) | (1u << 17);
    g_rumble_l = 0u;
    g_rumble_r = 0u;
    g_rumble_wdog = 0u;
}

static void xbara1_set_conn(uint16_t out_sig, uint8_t in_sig) {
    uint32_t reg_off = (uint32_t)(out_sig & 0xFEu);
    uint32_t shift = (out_sig & 1u) ? 8u : 0u;
    uint16_t v = REG16(XBARA1_BASE + reg_off);
    v = (uint16_t)((v & (uint16_t)~(0xFFu << shift)) | (uint16_t)((uint16_t)in_sig << shift));
    REG16(XBARA1_BASE + reg_off) = v;
}

static void haptics_pwm_init(void) {
    /* Enable XBARA1 clock and route active-LOW FLEXPWM4_FAULT0..3 to LOGIC_HIGH (0x01),
     * matching stock slot_a_bruce.bin @ 0x600d4a6c. */
    CCM_CCGR2 |= (3u << 22);
    __asm__ volatile("dsb sy");
    xbara1_set_conn(0x13Fu, 0x01u); /* FLEXPWM4_FAULT0 -> LOGIC_HIGH */
    xbara1_set_conn(0x140u, 0x01u); /* FLEXPWM4_FAULT1 -> LOGIC_HIGH */
    xbara1_set_conn(0x125u, 0x01u); /* FLEXPWM1..4_FAULT2 -> LOGIC_HIGH */
    xbara1_set_conn(0x126u, 0x01u); /* FLEXPWM1..4_FAULT3 -> LOGIC_HIGH */

    /* Mux FlexPWM4_PWMA02 (GPIO_B1_14) and FlexPWM4_PWMA03 (GPIO_B1_15) */
    REG32(0x401F81B4u) = 1u; /* ALT1: FLEXPWM4_PWMA02 */
    REG32(0x401F849Cu) = 1u; /* FLEXPWM4_PWMA2_SELECT_INPUT */
    REG32(0x401F83A4u) = 0x10B0u;
    REG32(0x401F81B8u) = 1u; /* ALT1: FLEXPWM4_PWMA03 */
    REG32(0x401F84A0u) = 1u; /* FLEXPWM4_PWMA3_SELECT_INPUT */
    REG32(0x401F83A8u) = 0x10B0u;

    /* Configure FlexPWM4 SM2 and SM3 matching stock PWM_Init + PWM_SetupPwm
     * (slot_a_bruce.bin @ 0x60053d08, 0x600cf510, 0x600d4b78).
     * Never touch DISMAP1 (+0x2E) — reserved on MIMXRT1061 (causes BusFault). */
    REG16(PWM4_BASE + 0x188u) &= (uint16_t)~((1u << 10) | (1u << 11)); /* Stop RUN */
    REG16(PWM4_BASE + 0x18Eu) |= 0x000Fu; /* FSTS0: clear latched fault flags */
    REG16(PWM4_BASE + 0x190u) = 0x0000u;  /* FFILT0 */
    REG16(PWM4_BASE + 0x182u) = 0x0000u;  /* MASK: unmasked */
    for (uint32_t sm = 2u; sm <= 3u; ++sm) {
        uint32_t sb = PWM4_BASE + (sm * 0x60u);
        REG16(sb + 0x2Cu) = 0x0000u;    /* DISMAP0: disable fault gating */
        REG16(sb + 0x04u) = (1u << 13); /* CTRL2: INDEP=1 */
        REG16(sb + 0x06u) =
            (1u << 10) | (6u << 4) | (1u << 2); /* CTRL: FULL=1, PRSC=6 (/64), LDMOD=1 */
        REG16(sb + 0x04u) |= (1u << 6);         /* CTRL2: FORCE */
        REG16(sb + 0x02u) = 0x0000u;            /* INIT */
        REG16(sb + 0x0Au) = (uint16_t)(PWM4_PERIOD_VAL1 / 2u);    /* VAL0 */
        REG16(sb + 0x0Eu) = PWM4_PERIOD_VAL1;                     /* VAL1 */
        REG16(sb + 0x12u) = 0x0000u;                              /* VAL2 (PWMA on) */
        REG16(sb + 0x16u) = 0x0000u;                              /* VAL3 (PWMA off = 0%) */
        REG16(sb + 0x30u) = 0x0000u;                              /* DTCNT0 */
        REG16(sb + 0x22u) = 0x0000u;                              /* OCTRL: active-HIGH */
        REG16(PWM4_BASE + 0x180u) |= (uint16_t)(1u << (8u + sm)); /* OUTEN: SM2/SM3 PWMA */
    }
    /* Immediate load (LDMOD=1) of INIT/VAL0/VAL1/VAL2/VAL3 into active registers */
    REG16(PWM4_BASE + 0x188u) |= (uint16_t)((1u << 2) | (1u << 3));
    for (uint32_t i = 0u; i < 1000u; ++i) {
        if ((REG16(PWM4_BASE + 0x188u) & ((1u << 2) | (1u << 3))) == 0u) {
            break;
        }
    }
    REG16(PWM4_BASE + 0x18Eu) |= 0x000Fu;
}

#if STADIA_DEBUG_CONSOLE
static void haptics_print_regs(const char *tag) {
    uint16_t fsts = REG16(PWM4_BASE + 0x18Eu);
    uint16_t outen = REG16(PWM4_BASE + 0x180u);
    uint16_t mctrl = REG16(PWM4_BASE + 0x188u);
    uint16_t c2 = REG16(PWM4_BASE + 0xC0u + 0x04u);
    uint16_t c = REG16(PWM4_BASE + 0xC0u + 0x06u);
    uint16_t v1 = REG16(PWM4_BASE + 0xC0u + 0x0Eu);
    uint16_t v3 = REG16(PWM4_BASE + 0xC0u + 0x16u);
    uint16_t cnt2 = REG16(PWM4_BASE + 0xC0u + 0x00u);
    uint16_t dis2 = REG16(PWM4_BASE + 0xC0u + 0x2Cu);
    usb_cdc_puts(tag);
    usb_cdc_puts(" FSTS=");
    usb_cdc_put_hex8((uint8_t)(fsts >> 8));
    usb_cdc_put_hex8((uint8_t)fsts);
    usb_cdc_puts(" OUT=");
    usb_cdc_put_hex8((uint8_t)(outen >> 8));
    usb_cdc_put_hex8((uint8_t)outen);
    usb_cdc_puts(" MC=");
    usb_cdc_put_hex8((uint8_t)(mctrl >> 8));
    usb_cdc_put_hex8((uint8_t)mctrl);
    usb_cdc_puts(" C2=");
    usb_cdc_put_hex8((uint8_t)(c2 >> 8));
    usb_cdc_put_hex8((uint8_t)c2);
    usb_cdc_puts(" C=");
    usb_cdc_put_hex8((uint8_t)(c >> 8));
    usb_cdc_put_hex8((uint8_t)c);
    usb_cdc_puts(" D2=");
    usb_cdc_put_hex8((uint8_t)(dis2 >> 8));
    usb_cdc_put_hex8((uint8_t)dis2);
    usb_cdc_puts(" V1=");
    usb_cdc_put_u32(v1);
    usb_cdc_puts(" V3=");
    usb_cdc_put_u32(v3);
    usb_cdc_puts(" CNT=");
    usb_cdc_put_u32(cnt2);
    usb_cdc_puts("\r\n");
    usb_cdc_poll();
}
#endif

static void haptics_set_motor(int is_right, uint8_t pct) {
    uint32_t sm = is_right ? 3u : 2u;
    uint32_t en_bit = 1u << (is_right ? 17u : 16u);
    uint32_t sb = PWM4_BASE + (sm * 0x60u);
    if (pct == 0u) {
        REG16(sb + 0x12u) = 0u;
        REG16(sb + 0x16u) = 0u;
        REG16(PWM4_BASE + 0x188u) |= (uint16_t)(1u << sm);         /* LDOK */
        GPIO_DR(GPIO2_BASE) |= en_bit;                             /* Active-LOW OFF */
        REG16(PWM4_BASE + 0x188u) &= (uint16_t)~(1u << (8u + sm)); /* Stop RUN */
    } else {
        if (pct > 100u)
            pct = 100u;
        /* Map non-zero intensity 1..100% -> 25..95% ERM duty so motor overcomes stiction */
        uint32_t duty = 25u + (((uint32_t)pct * 70u) / 100u);
        if (duty > 95u)
            duty = 95u;
        uint16_t val3 = (uint16_t)((duty * (uint32_t)PWM4_PERIOD_VAL1) / 100u);
        if (val3 == 0u)
            val3 = 1u;
        if (val3 >= PWM4_PERIOD_VAL1)
            val3 = (uint16_t)(PWM4_PERIOD_VAL1 - 1u);
        REG16(sb + 0x0Eu) = PWM4_PERIOD_VAL1;
        REG16(sb + 0x12u) = 0u;
        REG16(sb + 0x16u) = val3;
        REG16(PWM4_BASE + 0x188u) |= (uint16_t)(1u << sm);        /* LDOK first */
        GPIO_DR(GPIO2_BASE) &= ~en_bit;                           /* Active-LOW ON */
        REG16(PWM4_BASE + 0x188u) |= (uint16_t)(1u << (8u + sm)); /* Start RUN */
    }
}

static void haptics_stop_all(void) {
    haptics_set_motor(0, 0u);
    haptics_set_motor(1, 0u);
    g_rumble_l = 0u;
    g_rumble_r = 0u;
    g_rumble_wdog = 0u;
    rumble_env_reset(&g_rumble_env[0]);
    rumble_env_reset(&g_rumble_env[1]);
    g_rumble_classic[0] = g_rumble_classic[1] = 0u;
    g_rumble_haptic[0] = g_rumble_haptic[1] = 0u;
}

#if STADIA_NOR_SMOKE || STADIA_NOR_TRACE
/* Cold-boot diagnostics.  Haptics are the only output that does not depend on
 * USB, so every stage is reported as a buzz pattern:
 *   long pulses, sent twice = why the previous boot ended
 *       1 = power-on, 2 = software reset or CPU lockup, 3 = WDOG1/2,
 *       4 = WDOG3/RTWDOG, 5 = other
 *   short pulses = stage reached
 *       1 = vectors/haptics up, 2 = USB1 PLL/clock up, 3 = USB controller up
 * A fault reports (stage+1) long pulses twice and then halts instead of
 * resetting, so a crash stops looking like an invisible reboot loop. */
static volatile uint32_t g_smoke_stage;

static void smoke_buzz(uint32_t pulses, uint32_t on, uint32_t off) {
    for (uint32_t i = 0u; i < pulses; ++i) {
        haptics_set_motor(0, 100u);
        haptics_set_motor(1, 100u);
        delay_cycles(on);
        haptics_stop_all();
        delay_cycles(off);
    }
}

static uint32_t smoke_reset_cause(void) {
    uint32_t srsr = SRC_SRSR & 0x1FFu;
    SRC_SRSR = 0x1FFu; /* write-1-to-clear */
    if (srsr & (1u << 1))
        return 2u; /* lockup / SYSRESETREQ */
    if (srsr & (1u << 4))
        return 3u; /* WDOG1/2 */
    if (srsr & (1u << 7))
        return 4u; /* WDOG3 / RTWDOG */
    if (srsr & ((1u << 0) | (1u << 3)))
        return 1u; /* power-on */
    return 5u;
}

static void smoke_kick_watchdogs(void) {
    WDOG1_WSR = 0x5555u;
    WDOG1_WSR = 0xAAAAu;
    WDOG2_WSR = 0x5555u;
    WDOG2_WSR = 0xAAAAu;
    RTWDOG_CNT = 0xB480A602u; /* RTWDOG refresh sequence */
}

/* Microsecond delays for the diagnostics.  Once GPT1 is running (1 MHz tick)
 * the report timing is independent of the core clock, so the pulse pattern is
 * the same no matter how fast the bootloader left the CPU. */
static void diag_delay_us(uint32_t us) {
    if (g_ux_timer_ready) {
        uint32_t t0 = ux_now_us();
        while ((uint32_t)(ux_now_us() - t0) < us) {
        }
    } else {
        delay_cycles(us * 24u); /* fallback: assume 24 MHz */
    }
}

static void diag_buzz(uint32_t pulses, uint32_t on_us, uint32_t off_us) {
    for (uint32_t i = 0u; i < pulses; ++i) {
        haptics_set_motor(0, 100u);
        haptics_set_motor(1, 100u);
        diag_delay_us(on_us);
        haptics_stop_all();
        diag_delay_us(off_us);
    }
}

#endif

/* Fold the two rumble sources, apply the profile curve and user
 * strength, and drive the motors through the ERM envelope. Classic
 * magnitudes are ERM voltages in Xbox/Stadia profiles (linear), but
 * voice-coil amplitudes in the DualSense profile, where the sqrt curve
 * restores the authored force (see rumble_adapt.h). Switch HD codes
 * are already logarithmic/perceptual and arrive demixed, so they stay
 * linear here. PCM haptics amplitude gets the same VCA curve. */
static void rumble_apply(void) {
    uint8_t out[2];
    for (unsigned i = 0; i < 2; i++) {
        uint8_t classic = g_rumble_classic[i];
        if (g_controller_profile == PROFILE_DS)
            classic = rumble_curve_vca(classic);
        uint8_t target = rumble_soft_or(classic, rumble_curve_vca(g_rumble_haptic[i]));
        if (g_assistant_ui.selecting)
            target = 0u;
#if STADIA_A20
        target = (uint8_t)((uint32_t)target * g_a20_tuning[5] / 100u);
#endif
        out[i] = rumble_env_set(&g_rumble_env[i], target,
                                g_ux_timer_ready ? ux_now_us() : 0u);
    }
    int changed = (out[0] != g_rumble_l) || (out[1] != g_rumble_r);
    if (out[0] != g_rumble_l)
        haptics_set_motor(0, out[0]);
    if (out[1] != g_rumble_r)
        haptics_set_motor(1, out[1]);
    g_rumble_l = out[0];
    g_rumble_r = out[1];
    /* ~10 s safety watchdog @ ~12k ticks/s. SDL and games commonly set a
     * rumble effect once and refresh it seconds later (or rely on the
     * effect duration), so the old ~1.5 s cut long effects short; 10 s
     * still bounds a host that dies mid-effect. The config-app motor test
     * keeps its own short override below. */
    g_rumble_wdog = (g_rumble_env[0].target || g_rumble_env[1].target) ? 120000u : 0u;
    if (changed && g_usb_cfg && g_usb_dtr) {
        uint16_t fsts = REG16(PWM4_BASE + 0x18Eu);
        uint16_t mctrl = REG16(PWM4_BASE + 0x188u);
        usb_cdc_puts("RUMBLE L=");
        usb_cdc_put_u32(out[0]);
        usb_cdc_puts(" R=");
        usb_cdc_put_u32(out[1]);
        usb_cdc_puts(" FSTS=");
        usb_cdc_put_hex8((uint8_t)(fsts & 0xFFu));
        usb_cdc_puts(" MC=");
        usb_cdc_put_hex8((uint8_t)(mctrl >> 8));
        usb_cdc_puts("\r\n");
    }
}

void bt_set_rumble(uint8_t left_pct, uint8_t right_pct) {
    g_rumble_classic[0] = left_pct > 100u ? 100u : left_pct;
    g_rumble_classic[1] = right_pct > 100u ? 100u : right_pct;
    rumble_apply();
}

/* DualSense audio-haptics envelope (USB channels 3-4), folded under
 * classic rumble instead of fighting it packet by packet. */
void bt_set_haptics(uint8_t left_pct, uint8_t right_pct) {
    g_rumble_haptic[0] = left_pct > 100u ? 100u : left_pct;
    g_rumble_haptic[1] = right_pct > 100u ? 100u : right_pct;
    rumble_apply();
}

/* Settle kicks / stretched pulses when their deadline passes. Only
 * drives a motor on an actual envelope transition, so the battery
 * alert's direct motor use (watchdog idle) is never fought. */
static void rumble_env_poll_all(void) {
    if (!g_ux_timer_ready)
        return;
    uint32_t now = ux_now_us();
    for (unsigned i = 0; i < 2; i++) {
        uint8_t out = rumble_env_poll(&g_rumble_env[i], now);
        if (out != 0xFFu) {
            haptics_set_motor((int)i, out);
            if (i == 0u)
                g_rumble_l = out;
            else
                g_rumble_r = out;
        }
    }
}

/* Battery Fuel Gauge (BQ2742X @ LPI2C1 0x55) + Charger (BQ25601 @ LPI2C1 0x6B) */
static uint16_t g_bat_soc = 0xFFFFu;
static uint16_t g_bat_mv = 0u;
static int16_t g_bat_ma = 0;
static uint8_t g_bat_ma_ok = 0u;
static uint8_t g_chg_reg08 = 0xFFu;

/* Low-power suspend telemetry & configuration (preserved in DTCM across WFI) */
static uint8_t g_sleep_mode = 4u; /* 1=WAIT, 2=STOP, 3=STOP+PLLs-off, 4=STOP+PLLs-off+Weak-LDO */
static uint32_t g_sleep_count = 0u;
static uint8_t g_last_sleep_mode = 0u;
static uint8_t g_wake_bat_valid = 0u;
static int16_t g_wake_bat_ma = 0;
static uint16_t g_wake_bat_mv = 0u;
static uint16_t g_wake_bat_soc = 0xFFFFu;
static volatile uint8_t g_req_profile_toggle = 0u;
static volatile uint8_t g_req_pair_reset = 0u;
static volatile uint8_t g_req_led_level = 0xffu;
#if STADIA_DEBUG_CONSOLE
static volatile uint8_t g_req_sleep_mode = 0u;
static volatile uint8_t g_req_reconnect = 0u;
#endif

static uint32_t bt_link_key_count(void);

static void sleep_log_last(void) {
    if (!g_usb_cfg || !g_usb_dtr || g_sleep_count == 0u) {
        return;
    }
    usb_cdc_puts("LAST SLEEP #");
    usb_cdc_put_u32(g_sleep_count);
    usb_cdc_puts(" mode=");
    usb_cdc_put_u32(g_last_sleep_mode);
    usb_cdc_puts(" wake_ma=");
    if (g_wake_bat_valid & 1u)
        usb_cdc_put_i32((int32_t)g_wake_bat_ma);
    else
        usb_cdc_puts("--");
    usb_cdc_puts(" wake_mv=");
    if (g_wake_bat_valid & 2u)
        usb_cdc_put_u32(g_wake_bat_mv);
    else
        usb_cdc_puts("--");
    usb_cdc_puts(" wake_soc=");
    if (g_wake_bat_valid & 4u)
        usb_cdc_put_u32(g_wake_bat_soc);
    else
        usb_cdc_puts("--");
    usb_cdc_puts("% keys=");
    usb_cdc_put_u32(bt_link_key_count());
    usb_cdc_puts("\r\n");
}

static void bq2742x_wake_pulse(void) {
    /* GPIO2_28 (GPIO_B1_12) is BQ2742X GPOUT (slot_a_bruce.bin @ 0x60068a00):
     * drive HIGH -> LOW (~2 ms) -> HIGH (~2 ms) -> release Hi-Z input. */
    IOMUXC_GPR_GPR(1) &= ~(1u << 28);
    REG32(0x401F81ACu) = 5u;
    REG32(0x401F839Cu) = 0x10B0u;
    GPIO_DR(GPIO2_BASE) |= (1u << 28);
    GPIO_GDIR(GPIO2_BASE) |= (1u << 28);
    delay_cycles(200000u);
    GPIO_DR(GPIO2_BASE) &= ~(1u << 28);
    delay_cycles(200000u);
    GPIO_DR(GPIO2_BASE) |= (1u << 28);
    delay_cycles(200000u);
    GPIO_GDIR(GPIO2_BASE) &= ~(1u << 28);
}

static void lpuart3_drain_rx(void);

typedef struct {
    uint16_t soc, mv;
    int16_t ma;
    uint8_t reg08;
    uint8_t soc_ok, mv_ok, ma_ok, chg_ok;
} battery_reading_t;

static void battery_apply(const battery_reading_t *rd, int log_now) {
    uint16_t soc = rd->soc, mv = rd->mv;
    int16_t ma = rd->ma;
    uint8_t reg08 = rd->reg08;
    int soc_ok = rd->soc_ok, mv_ok = rd->mv_ok, ma_ok = rd->ma_ok, chg_ok = rd->chg_ok;
#if STADIA_A20
    g_a20_battery_flags =
        (uint8_t)((soc_ok ? 1u : 0u) | (mv_ok ? 2u : 0u) | (ma_ok ? 4u : 0u) | (chg_ok ? 8u : 0u));
    if (chg_ok) {
        if (((reg08 >> 3) & 3u) == 1u || ((reg08 >> 3) & 3u) == 2u)
            g_a20_battery_flags |= 16u;
        if (reg08 & 4u)
            g_a20_battery_flags |= 32u;
    }
#endif
    static uint8_t soc_failures;
    if (soc_ok) {
        g_bat_soc = soc;
        soc_failures = 0u;
    } else {
        if (++soc_failures >= 3u) {
            soc_failures = 0u;
            g_bat_soc = 0xFFFFu; /* unknown, not a stale percent */
        }
    }
    if (mv_ok)
        g_bat_mv = mv;
    if (ma_ok) {
        g_bat_ma = ma;
        g_bat_ma_ok = 1u;
    }
    static uint8_t chg_failures;
    if (chg_ok) {
        g_chg_reg08 = reg08;
        chg_failures = 0u;
    } else {
        /* A charger that stops answering must not leave a stale
         * "charging" state owning the LED (and the battery alert)
         * forever; three failed polls (~16 s) mark it unread. */
        if (++chg_failures >= 3u) {
            chg_failures = 0u;
            g_chg_reg08 = 0xFFu;
        }
    }

    uint8_t level_nibble = 0x80u; /* Full default */
    if (soc_ok) {
        if (soc >= 75u)
            level_nibble = 0x80u;
        else if (soc >= 50u)
            level_nibble = 0x60u;
        else if (soc >= 25u)
            level_nibble = 0x40u;
        else if (soc >= 10u)
            level_nibble = 0x20u;
        else
            level_nibble = 0x00u;
    } else if (mv_ok) {
        if (mv >= 4000u)
            level_nibble = 0x80u;
        else if (mv >= 3800u)
            level_nibble = 0x60u;
        else if (mv >= 3650u)
            level_nibble = 0x40u;
        else if (mv >= 3500u)
            level_nibble = 0x20u;
        else
            level_nibble = 0x00u;
    }

    uint8_t chg_bit = 0x00u;
    if (chg_ok) {
        uint8_t chrg_stat = (uint8_t)((reg08 >> 3) & 0x03u);
        uint8_t pg_stat = (uint8_t)((reg08 >> 2) & 0x01u);
        if (chrg_stat == 1u || chrg_stat == 2u || (pg_stat && soc_ok && soc >= 95u)) {
            chg_bit = 0x10u;
        }
    } else if (!soc_ok && !mv_ok) {
        chg_bit = 0x10u; /* Fallback 0x90 when neither gauge nor charger responds */
    }
    g_bt.battery_byte = (uint8_t)(level_nibble | chg_bit);

    if (log_now && g_usb_cfg && g_usb_dtr) {
        usb_cdc_puts("BAT soc=");
        if (soc_ok)
            usb_cdc_put_u32(soc);
        else
            usb_cdc_puts("--");
        usb_cdc_puts("% mv=");
        if (mv_ok)
            usb_cdc_put_u32(mv);
        else
            usb_cdc_puts("--");
        usb_cdc_puts(" ma=");
        if (ma_ok)
            usb_cdc_put_i32((int32_t)ma);
        else
            usb_cdc_puts("--");
        usb_cdc_puts(" chg08=");
        if (chg_ok)
            usb_cdc_put_hex8(reg08);
        else
            usb_cdc_puts("--");
        usb_cdc_puts(" hid=0x");
        usb_cdc_put_hex8(g_bt.battery_byte);
        usb_cdc_puts("\r\n");
    }
}

/* One gauge/charger register per step. The periodic poll runs stepped
 * from the main loop so four blocking I2C reads never land in one pass;
 * boot, wake and banner keep the synchronous full read. Steps are gated
 * by the caller to >=100 us apart for the BQ2742X t_BUF >= 66 us. */
static battery_reading_t g_battery_step;
static uint8_t g_battery_step_idx; /* 0 idle, 1..4 next register, 5 apply */

static void battery_poll_start(void) {
    g_battery_step = (battery_reading_t){.soc = 0xFFFFu, .reg08 = 0xFFu};
    g_battery_step_idx = 1u;
}

static int battery_poll_step(void) {
    battery_reading_t *rd = &g_battery_step;
    switch (g_battery_step_idx) {
    case 1:
        rd->soc_ok =
            (uint8_t)(lpi2c_read_u16_le(LPI2C1_BASE, 0x55u, 0x1Cu, &rd->soc) == 0 && rd->soc <= 100u);
        break;
    case 2:
        rd->mv_ok = (uint8_t)(lpi2c_read_u16_le(LPI2C1_BASE, 0x55u, 0x04u, &rd->mv) == 0 &&
                              rd->mv >= 2500u && rd->mv <= 5000u);
        break;
    case 3: {
        uint16_t ma_raw = 0u;
        rd->ma_ok = (uint8_t)(lpi2c_read_u16_le(LPI2C1_BASE, 0x55u, 0x10u, &ma_raw) == 0);
        rd->ma = (int16_t)ma_raw;
        if (rd->ma < -5000 || rd->ma > 5000)
            rd->ma_ok = 0u;
        break;
    }
    case 4:
        rd->chg_ok = (uint8_t)(lpi2c_read_reg(LPI2C1_BASE, 0x6Bu, 0x08u, &rd->reg08) == 0);
        break;
    case 5:
        battery_apply(rd, 1);
        g_battery_step_idx = 0u;
        return 0;
    default:
        return 0;
    }
    ++g_battery_step_idx;
    lpuart3_drain_rx();
    return 1;
}

static void battery_poll_and_update(int log_now) {
    battery_poll_start();
    while (g_battery_step_idx != 0u) {
        if (g_battery_step_idx == 5u) {
            battery_apply(&g_battery_step, log_now);
            g_battery_step_idx = 0u;
            break;
        }
        (void)battery_poll_step();
        if (g_battery_step_idx != 0u && g_battery_step_idx < 5u)
            delay_cycles(20000u); /* BQ2742X t_BUF >= 66 us between commands */
    }
}

#define BT_RX_RING_SIZE (STADIA_XBOX_A2DP ? 8192u : 512u)
static uint8_t g_rx_ring[BT_RX_RING_SIZE] AUDIO_RAM;
static volatile uint32_t g_rx_head = 0u;
static volatile uint32_t g_rx_tail = 0u;

/* Bluetooth UART fault counters, cumulative since boot. Read back over
 * the CDC console and config op 0x70. */
static uint32_t g_bt_uart_overruns;
static uint32_t g_bt_ring_drops;
static uint32_t g_bt_uart_tx_timeouts;
static uint32_t g_bt_acl_oversize;
static uint32_t g_bt_rx_resyncs;
static uint32_t g_bt_reconn_timeouts;
static uint32_t g_bt_acl_stall_resets;
static uint32_t g_acl_last_complete_us;

void bt_acl_completed(void) {
    g_acl_last_complete_us = ux_now_us();
}

static void lpuart3_drain_rx(void) {
    for (uint32_t i = 0u; i < 16u; ++i) {
        uint32_t stat = LPUART_STAT(LPUART3_BASE);
        if (stat & (1u << 19)) {
            ++g_bt_uart_overruns;
            LPUART_STAT(LPUART3_BASE) = (1u << 19);
        }
        if ((stat & (1u << 21)) == 0u) {
            break;
        }
        uint8_t b = (uint8_t)(LPUART_DATA(LPUART3_BASE) & 0xFFu);
        uint32_t next = (g_rx_head + 1u) & (BT_RX_RING_SIZE - 1u);
        if (next != g_rx_tail) {
            g_rx_ring[g_rx_head] = b;
            g_rx_head = next;
        } else {
            ++g_bt_ring_drops;
        }
    }
}

/* Bounded TDRE wait: a wedged UART drops the byte instead of hanging
 * the main loop. 100k drain iterations is far past one byte time even
 * at the 115200 bootstrap baud. */
static void lpuart3_putc(uint8_t ch) {
    for (uint32_t i = 0u; i < 100000u; ++i) {
        if (LPUART_STAT(LPUART3_BASE) & (1u << 23)) {
            LPUART_DATA(LPUART3_BASE) = ch;
            return;
        }
        lpuart3_drain_rx();
    }
    ++g_bt_uart_tx_timeouts;
}

void bt_uart_write(const uint8_t *data, uint32_t len) {
    for (uint32_t i = 0u; i < len; ++i) {
        lpuart3_putc(data[i]);
    }
}

static int lpuart3_getc_timeout(uint8_t *out, uint32_t max_loops) {
    for (uint32_t i = 0u; i < max_loops; ++i) {
        if ((i & 0xFFFFFu) == 0u)
            watchdog_kick(); /* HCD download waits here per packet */
        usb_cdc_poll();
        lpuart3_drain_rx();
        if (g_rx_tail != g_rx_head) {
            *out = g_rx_ring[g_rx_tail];
            g_rx_tail = (g_rx_tail + 1u) & (BT_RX_RING_SIZE - 1u);
            return 0;
        }
    }
    return -1;
}

static uint32_t hci_read_event(uint8_t *evt, uint32_t max_len, uint32_t timeout) {
    uint8_t b = 0u;
    for (uint32_t tries = 0u; tries < 32u; ++tries) {
        if (lpuart3_getc_timeout(&b, timeout) != 0) {
            return 0u;
        }
        if (b == 0x04u) {
            break;
        }
    }
    if (b != 0x04u) {
        return 0u;
    }
    uint8_t hdr[2] = {0};
    if (lpuart3_getc_timeout(&hdr[0], timeout) != 0 ||
        lpuart3_getc_timeout(&hdr[1], timeout) != 0) {
        return 0u;
    }
    uint32_t plen = hdr[1];
    if (2u + plen > max_len) {
        return 0u;
    }
    evt[0] = hdr[0];
    evt[1] = hdr[1];
    for (uint32_t i = 0u; i < plen; ++i) {
        if (lpuart3_getc_timeout(&evt[2u + i], timeout) != 0) {
            return 0u;
        }
    }
    return 2u + plen;
}

static int hci_send_cmd(uint16_t opcode, const uint8_t *params, uint8_t len, uint8_t *evt_out,
                        uint32_t max_evt) {
    uint8_t evt_buf[64];
    uint8_t *eb = (evt_out && max_evt >= 16u) ? evt_out : evt_buf;
    uint32_t ecap = (evt_out && max_evt >= 16u) ? max_evt : (uint32_t)sizeof(evt_buf);

    lpuart3_putc(0x01u);
    lpuart3_putc((uint8_t)(opcode & 0xFFu));
    lpuart3_putc((uint8_t)(opcode >> 8));
    lpuart3_putc(len);
    for (uint8_t i = 0u; i < len; ++i) {
        lpuart3_putc(params[i]);
    }
    uint32_t tc_wait = 0u;
    while ((LPUART_STAT(LPUART3_BASE) & (1u << 22)) == 0u) {
        if (++tc_wait >= 1000000u) {
            ++g_bt_uart_tx_timeouts;
            return -1;
        }
    }

    for (uint32_t r = 0u; r < 8u; ++r) {
        uint32_t elen = hci_read_event(eb, ecap, 4000000u);
        if (elen == 0u) {
            return -1;
        }
        if (eb[0] == 0x0Eu && elen >= 6u && eb[3] == (uint8_t)(opcode & 0xFFu) &&
            eb[4] == (uint8_t)(opcode >> 8)) {
            return (eb[5] == 0x00u) ? 0 : -2;
        }
    }
    return -1;
}

#if STADIA_XBOX_AUDIO_PROBE
static int audio_probe_fast_uart(void) {
    uint8_t evt[32] = {0}, bd[6], p[6];
    g_audio_probe.fast_attempted = 1u;
    if (hci_send_cmd(0x1009u, 0, 0u, evt, sizeof(evt)) != 0 ||
        !audio_probe_hci_complete(evt, 2u + evt[1], 0x1009u, 6u))
        return 0;
    for (unsigned i = 0u; i < 6u; ++i)
        bd[i] = evt[6u + i];
    audio_probe_baud_params(p);
    if (hci_send_cmd(0xfc18u, p, sizeof(p), evt, sizeof(evt)) != 0)
        return 0;
    g_audio_probe.fast_command_ok = 1u;
    /* FC18 completion is received at the OLD baud. Allow the radio to change,
     * then update only the MCU UART. On any error the caller power-cycles the
     * radio and repeats the normal 115200 bootstrap once, never flash/fuses. */
    delay_cycles(5000000u);
    LPUART_CTRL(LPUART3_BASE) &= ~((1u << 19) | (1u << 18));
    LPUART_BAUD(LPUART3_BASE) = AUDIO_PROBE_UART_REG;
    LPUART_FIFO(LPUART3_BASE) = 0xc088u;
    LPUART_STAT(LPUART3_BASE) = 0xc01fc000u;
    g_rx_head = g_rx_tail = 0u;
    LPUART_CTRL(LPUART3_BASE) |= (1u << 19) | (1u << 18);
    DIAG_STATUS->bt_uart_baud_reg = AUDIO_PROBE_UART_REG;
    for (unsigned check = 0u; check < 3u; ++check) {
        if (hci_send_cmd(0x1009u, 0, 0u, evt, sizeof(evt)) != 0 ||
            !audio_probe_hci_complete(evt, 2u + evt[1], 0x1009u, 6u))
            return 0;
        for (unsigned i = 0u; i < 6u; ++i)
            if (evt[6u + i] != bd[i])
                return 0;
        ++g_audio_probe.fast_verify_count;
    }
    return 1;
}

static void audio_probe_query_radio(void) {
    uint8_t evt[32] = {0};
    g_audio_probe.features_valid = g_audio_probe.buffers_valid = 0u;
    if (hci_send_cmd(0x1003u, 0, 0u, evt, sizeof(evt)) == 0)
        (void)audio_probe_features(&g_audio_probe, evt, 2u + evt[1]);
    if (hci_send_cmd(0x1005u, 0, 0u, evt, sizeof(evt)) == 0)
        (void)audio_probe_buffers(&g_audio_probe, evt, 2u + evt[1]);
#if STADIA_XBOX_A2DP
    if (g_audio_probe.buffers_valid && g_audio_probe.acl_packets)
        g_acl_limit = g_audio_probe.acl_packets < 8u ? (uint8_t)g_audio_probe.acl_packets : 8u;
#endif
}
#endif

#if STADIA_DEBUG_CONSOLE
typedef struct {
    const char *name;
    uint8_t port_idx;
    uint8_t pin;
    uint32_t mux_reg;
} probe_pin_t;

/* Excluded from sweep: GPIO2_10 (L2/R2 Hall EN), GPIO2_28 (BQ2742X GPOUT), GPIO4_03 (PMIC_KILL companion) */
static const probe_pin_t k_probe_pins[12] = {
    {"GPIO1_01", 0u, 1u, 0x401F80C0u},  {"GPIO1_03", 0u, 3u, 0x401F80C8u},
    {"GPIO1_14", 0u, 14u, 0x401F80F4u}, {"GPIO2_06", 1u, 6u, 0x401F8154u},
    {"GPIO2_07", 1u, 7u, 0x401F8158u},  {"GPIO2_24", 1u, 24u, 0x401F819Cu},
    {"GPIO3_21", 2u, 21u, 0x401F80A0u}, {"GPIO3_23", 2u, 23u, 0x401F80A8u},
    {"GPIO3_26", 2u, 26u, 0x401F80B4u}, {"GPIO4_27", 3u, 27u, 0x401F8080u},
    {"GPIO4_28", 3u, 28u, 0x401F8084u}, {"GPIO4_29", 3u, 29u, 0x401F8088u},
};

static void probe_drive_pin(uint32_t idx, int val) {
    const probe_pin_t *p = &k_probe_pins[idx];
    uint32_t gbase = k_gpio_bases[p->port_idx];
    uint32_t mask = 1u << p->pin;
    *(volatile uint32_t *)p->mux_reg = 5u;
    if (val) {
        GPIO_DR(gbase) |= mask;
    } else {
        GPIO_DR(gbase) &= ~mask;
    }
    GPIO_GDIR(gbase) |= mask;
}

static void probe_release_pin(uint32_t idx) {
    const probe_pin_t *p = &k_probe_pins[idx];
    GPIO_GDIR(k_gpio_bases[p->port_idx]) &= ~(1u << p->pin);
}

static void probe_print_adc(const char *tag, const char *name, int level) {
    uint16_t in8 = adc_read_avg(ADC1_BASE, 8u);
    uint16_t in13 = adc_read_avg(ADC1_BASE, 13u);
    uint16_t lx = adc_read_avg(ADC1_BASE, 11u);
    usb_cdc_puts(tag);
    usb_cdc_puts(" ");
    usb_cdc_puts(name);
    usb_cdc_puts("=");
    usb_cdc_puts(level < 0 ? "Z" : (level ? "1" : "0"));
    usb_cdc_puts(" IN8=");
    usb_cdc_put_u32(in8);
    usb_cdc_puts(" IN13=");
    usb_cdc_put_u32(in13);
    usb_cdc_puts(" LX=");
    usb_cdc_put_u32(lx);
    usb_cdc_puts("\r\n");
    usb_cdc_poll();
}

static void i2c_dump_chip(uint32_t bus_num, uint32_t base, uint8_t addr7) {
    usb_cdc_puts("I2C CHIP bus=");
    usb_cdc_put_u32(bus_num);
    usb_cdc_puts(" addr=0x");
    usb_cdc_put_hex8(addr7);
    usb_cdc_puts("\r\n");
    for (uint32_t row = 0u; row < 0x80u; row += 16u) {
        usb_cdc_puts("  ");
        usb_cdc_put_hex8((uint8_t)row);
        usb_cdc_puts(":");
        for (uint32_t col = 0u; col < 16u; ++col) {
            uint8_t v = 0u;
            usb_cdc_puts(" ");
            if (lpi2c_read_reg(base, addr7, (uint8_t)(row + col), &v) == 0) {
                usb_cdc_put_hex8(v);
            } else {
                usb_cdc_puts("--");
            }
        }
        usb_cdc_puts("\r\n");
        usb_cdc_poll();
    }
}

static void i2c_scan_and_dump(void) {
    usb_cdc_puts("I2C SCAN START\r\n");
    for (uint32_t idx = 0u; idx < 2u; ++idx) {
        uint32_t base = k_i2c_candidates[idx].base;
        i2c_ensure_bus(idx);
        for (uint8_t addr = 0x08u; addr <= 0x77u; ++addr) {
            uint8_t v0 = 0u;
            if (lpi2c_read_reg(base, addr, 0x00u, &v0) == 0) {
                i2c_dump_chip(idx + 1u, base, addr);
            }
            usb_cdc_poll();
        }
    }
    usb_cdc_puts("I2C SCAN DONE\r\n");
}

static int parse_hex_tok(const char **p, uint32_t *out) {
    const char *s = *p;
    while (*s == ' ' || *s == '\t') {
        s++;
    }
    if (*s == '\0') {
        return -1;
    }
    if (s[0] == '0' && (s[1] == 'x' || s[1] == 'X')) {
        s += 2;
    }
    uint32_t v = 0u;
    int digits = 0;
    while (*s != '\0' && *s != ' ' && *s != '\t') {
        uint8_t d;
        if (*s >= '0' && *s <= '9')
            d = (uint8_t)(*s - '0');
        else if (*s >= 'a' && *s <= 'f')
            d = (uint8_t)(10 + *s - 'a');
        else if (*s >= 'A' && *s <= 'F')
            d = (uint8_t)(10 + *s - 'A');
        else
            return -1;
        v = (v << 4) | d;
        digits++;
        s++;
    }
    if (digits == 0) {
        return -1;
    }
    *p = s;
    *out = v;
    return 0;
}

static void handle_w_cmd(const char *line) {
    const char *p = line + 1;
    uint32_t bus = 0u, addr = 0u, reg = 0u, val = 0u;
    if (parse_hex_tok(&p, &bus) < 0 || parse_hex_tok(&p, &addr) < 0 ||
        parse_hex_tok(&p, &reg) < 0 || parse_hex_tok(&p, &val) < 0 || bus < 1u || bus > 2u) {
        usb_cdc_puts("W ERR usage: w <1|2> <addr> <reg> <val>\r\n");
        return;
    }
    uint32_t base = k_i2c_candidates[bus - 1u].base;
    i2c_ensure_bus(bus - 1u);
    int rc = lpi2c_write_reg(base, (uint8_t)addr, (uint8_t)reg, (uint8_t)val);
    for (uint32_t w = 0u; w < 50u; ++w) {
        delay_cycles(120000u);
        lpuart3_drain_rx();
        usb_cdc_poll();
    }
    uint8_t rd = 0xEEu;
    int rrc = lpi2c_read_reg(base, (uint8_t)addr, (uint8_t)reg, &rd);
    uint16_t in8 = adc_read_avg(ADC1_BASE, 8u);
    uint16_t in13 = adc_read_avg(ADC1_BASE, 13u);
    uint16_t lx = adc_read_avg(ADC1_BASE, 11u);
    usb_cdc_puts("W bus=");
    usb_cdc_put_u32(bus);
    usb_cdc_puts(" addr=");
    usb_cdc_put_hex8((uint8_t)addr);
    usb_cdc_puts(" reg=");
    usb_cdc_put_hex8((uint8_t)reg);
    usb_cdc_puts(" val=");
    usb_cdc_put_hex8((uint8_t)val);
    usb_cdc_puts(" rc=");
    usb_cdc_put_u32((uint32_t)(rc == 0 ? 0 : 1));
    usb_cdc_puts(" rd=");
    if (rrc == 0)
        usb_cdc_put_hex8(rd);
    else
        usb_cdc_puts("--");
    usb_cdc_puts(" IN8=");
    usb_cdc_put_u32(in8);
    usb_cdc_puts(" IN13=");
    usb_cdc_put_u32(in13);
    usb_cdc_puts(" LX=");
    usb_cdc_put_u32(lx);
    usb_cdc_puts("\r\n");
}

static int parse_dec_tok(const char **p, uint32_t *out) {
    const char *s = *p;
    while (*s == ' ' || *s == '\t')
        s++;
    if (*s < '0' || *s > '9')
        return -1;
    uint32_t v = 0u;
    while (*s >= '0' && *s <= '9') {
        v = (v * 10u) + (uint32_t)(*s - '0');
        s++;
    }
    *p = s;
    *out = v;
    return 0;
}

static void handle_m_cmd(const char *line) {
    const char *p = line + 1;
    uint32_t lv = 0u, rv = 0u;
    if (parse_dec_tok(&p, &lv) < 0 || parse_dec_tok(&p, &rv) < 0 || lv > 100u || rv > 100u) {
        usb_cdc_puts("M ERR usage: m <L 0..100> <R 0..100>\r\n");
        return;
    }
    bt_set_rumble((uint8_t)lv, (uint8_t)rv);
}

static void usb_cdc_put_hex32(uint32_t v) {
    for (int shift = 24; shift >= 0; shift -= 8) {
        usb_cdc_put_hex8((uint8_t)(v >> shift));
    }
}

#if STADIA_XBOX_AUDIO_PROBE
static void audio_probe_dump(void) {
#if STADIA_BLE_PROFILE
    if (g_controller_profile == PROFILE_STADIA_BLE) {
        usb_cdc_puts("BLE HOGP connected=");
        usb_cdc_put_u32(g_ble.connected);
        usb_cdc_puts(" encrypted=");
        usb_cdc_put_u32(g_ble.encrypted);
        usb_cdc_puts(" smp=");
        usb_cdc_put_u32(g_ble.smp);
        usb_cdc_puts(" mtu=");
        usb_cdc_put_u32(g_ble.mtu);
        usb_cdc_puts(" input_cccd=");
        usb_cdc_put_u32(g_ble.cccd_input);
        usb_cdc_puts(" att_requests=");
        usb_cdc_put_u32(g_ble.att_requests);
        usb_cdc_puts(" notifications=");
        usb_cdc_put_u32(g_ble.notifications);
        usb_cdc_puts(" pair_failures=");
        usb_cdc_put_u32(g_ble.pair_failures);
        usb_cdc_puts(" local_fail=");
        usb_cdc_put_u32(g_ble.last_pair_reason);
        usb_cdc_puts(" peer_fail=");
        usb_cdc_put_u32(g_ble.last_peer_reason);
        usb_cdc_puts(" peer_auth=0x");
        usb_cdc_put_hex8(g_ble.peer_auth);
        usb_cdc_puts(" SC=");
        usb_cdc_put_u32(g_ble.secure_connection);
#if STADIA_BLE_SC
        usb_cdc_puts(" SC_available=");
        usb_cdc_put_u32(g_sc.available);
        usb_cdc_puts(" SC_stage=");
        usb_cdc_put_u32(g_sc.stage);
        usb_cdc_puts(" SC_status=0x");
        usb_cdc_put_hex8(g_sc.last_status);
#endif
        usb_cdc_puts(" report_map_bytes=");
        usb_cdc_put_u32(BLE_MAP_LEN);
#if STADIA_BLE_RECONNECT_FIX
        usb_cdc_puts(" last_peer=");
        usb_cdc_put_u32(g_ble_last_valid);
#endif
        unsigned keys = 0;
        for (unsigned i = 0; i < 4; ++i)
            keys += g_ble_bonds[i].valid ? 1u : 0u;
        usb_cdc_puts(" RAM_bonds=");
        usb_cdc_put_u32(keys);
        usb_cdc_puts(" audio=0\r\n");
        return;
    }
#endif
    if (!profile_has_audio(g_controller_profile)) {
        usb_cdc_puts("AUDIO A1: select Xbox first; other profiles unchanged\r\n");
        return;
    }
#if STADIA_XBOX_A2DP
    a2dp_print_status();
    if (g_a2dp.state == A2DP_STREAMING)
        return; /* don't dump I2C/USB during media */
#elif STADIA_XBOX_AUDIO_TONE
    usb_cdc_puts("AUDIO A2 LOCAL TONE TEST; A2DP=0; output only on explicit console t\r\n");
    audio_tone_print_result();
#else
    usb_cdc_puts("AUDIO A1 DIAGNOSTICS ONLY; A2DP=0 PCM=0 codec_writes=0\r\n");
#endif
    usb_cdc_puts("AUDIO UART baud_reg=0x");
    usb_cdc_put_hex32(DIAG_STATUS->bt_uart_baud_reg);
    usb_cdc_puts(" target=1500000 attempted=");
    usb_cdc_put_u32(g_audio_probe.fast_attempted);
    usb_cdc_puts(" cmd_ok=");
    usb_cdc_put_u32(g_audio_probe.fast_command_ok);
    usb_cdc_puts(" verified=");
    usb_cdc_put_u32(g_audio_probe.fast_verify_count);
    usb_cdc_puts(" fallback=");
    usb_cdc_put_u32(g_audio_probe.fallback);
    usb_cdc_puts(" overruns=");
    usb_cdc_put_u32(g_bt_uart_overruns);
    usb_cdc_puts(" ring_drops=");
    usb_cdc_put_u32(g_bt_ring_drops);
    usb_cdc_puts(" tx_timeouts=");
    usb_cdc_put_u32(g_bt_uart_tx_timeouts);
    usb_cdc_puts(" acl_oversize=");
    usb_cdc_put_u32(g_bt_acl_oversize);
    usb_cdc_puts(" rx_resyncs=");
    usb_cdc_put_u32(g_bt_rx_resyncs);
    usb_cdc_puts("\r\nAUDIO HCI features_valid=");
    usb_cdc_put_u32(g_audio_probe.features_valid);
    usb_cdc_puts(" features=");
    for (unsigned i = 0u; i < 8u; ++i)
        usb_cdc_put_hex8(g_audio_probe.features[i]);
    usb_cdc_puts(" buffers_valid=");
    usb_cdc_put_u32(g_audio_probe.buffers_valid);
    usb_cdc_puts(" acl_bytes=");
    usb_cdc_put_u32(g_audio_probe.acl_bytes);
    usb_cdc_puts(" acl_packets=");
    usb_cdc_put_u32(g_audio_probe.acl_packets);
    usb_cdc_puts("\r\n");
    i2c_ensure_bus(0u);
    for (unsigned i = 0u; i < sizeof(k_audio_probe_codec_regs); ++i) {
        uint8_t reg = k_audio_probe_codec_regs[i];
        uint16_t v = 0u;
        int rc = audio_probe_codec_read(LPI2C1_BASE, reg, &v);
        usb_cdc_puts("AUDIO WM8904 reg=");
        usb_cdc_put_hex8(reg);
        usb_cdc_puts(" value=");
        if (rc == 0) {
            usb_cdc_put_hex8((uint8_t)(v >> 8));
            usb_cdc_put_hex8((uint8_t)v);
        } else
            usb_cdc_puts("ERR");
        if (reg == 0u)
            usb_cdc_puts(rc == 0 && v == 0x8904u ? " ID_OK" : " ID_UNVERIFIED");
        usb_cdc_puts("\r\n");
        lpuart3_drain_rx();
        usb_cdc_poll();
    }
    for (unsigned i = 0u; i < sizeof(k_audio_probe_jack_regs); ++i) {
        uint8_t reg = k_audio_probe_jack_regs[i], v = 0u;
        int rc = lpi2c_read_reg(LPI2C1_BASE, 0x3bu, reg, &v);
        usb_cdc_puts("AUDIO TS3A227E reg=");
        usb_cdc_put_hex8(reg);
        usb_cdc_puts(" value=");
        if (rc == 0)
            usb_cdc_put_hex8(v);
        else
            usb_cdc_puts("ERR");
        if (reg == 0x0bu && rc == 0)
            usb_cdc_puts((v & 8u) ? " JACK_INSERTED" : " JACK_NOT_INSERTED");
        usb_cdc_puts("\r\n");
        lpuart3_drain_rx();
        usb_cdc_poll();
    }
    /* Read CCM/IOMUX only; do not touch clock-gated SAI peripheral registers. */
    usb_cdc_puts("AUDIO CLOCK ccgr5=0x");
    usb_cdc_put_hex32(CCM_CCGR5);
    usb_cdc_puts(" cscmr1=0x");
    usb_cdc_put_hex32(REG32(0x400fc01cu));
    usb_cdc_puts(" cscdr1=0x");
    usb_cdc_put_hex32(CCM_CSCDR1);
    usb_cdc_puts(" cs1cdr=0x");
    usb_cdc_put_hex32(REG32(0x400fc028u));
    usb_cdc_puts("\r\nAUDIO PINS mclk=0x");
    usb_cdc_put_hex32(REG32(0x401f8120u));
    usb_cdc_puts(" bclk=0x");
    usb_cdc_put_hex32(REG32(0x401f8134u));
    usb_cdc_puts(" data=0x");
    usb_cdc_put_hex32(REG32(0x401f8130u));
    usb_cdc_puts(" sync=0x");
    usb_cdc_put_hex32(REG32(0x401f8138u));
#if STADIA_XBOX_A2DP
    usb_cdc_puts("\r\nAUDIO A3 END\r\n");
#elif STADIA_XBOX_AUDIO_TONE
    usb_cdc_puts("\r\nAUDIO A2 END (j only reads; t requests local output)\r\n");
#else
    usb_cdc_puts("\r\nAUDIO A1 END (no sound is generated)\r\n");
#endif
}
#endif

static void dump_power_regs(void) {
    CCM_CCGR6 |= (3u << 6);
    __asm__ volatile("dsb sy" ::: "memory");
    usb_cdc_puts("PWR CBCDR=");
    usb_cdc_put_hex32(CCM_CBCDR);
    usb_cdc_puts(" CBCMR=");
    usb_cdc_put_hex32(CCM_CBCMR);
    usb_cdc_puts(" CLPCR=");
    usb_cdc_put_hex32(CCM_CLPCR);
    usb_cdc_puts("\r\nPWR ARM=");
    usb_cdc_put_hex32(CCM_ANALOG_PLL_ARM);
    usb_cdc_puts(" SYS=");
    usb_cdc_put_hex32(CCM_ANALOG_PLL_SYS);
    usb_cdc_puts(" USB1=");
    usb_cdc_put_hex32(CCM_ANALOG_PLL_USB1);
    usb_cdc_puts("\r\nPWR 1P1=");
    usb_cdc_put_hex32(PMU_REG_1P1);
    usb_cdc_puts(" 2P5=");
    usb_cdc_put_hex32(PMU_REG_2P5);
    usb_cdc_puts(" MISC0=");
    usb_cdc_put_hex32(PMU_MISC0);
    usb_cdc_puts(" XTAL=");
    usb_cdc_put_hex32(XTALOSC24M_LP);
    usb_cdc_puts("\r\nPWR DCDC0=");
    usb_cdc_put_hex32(DCDC_REG0);
    usb_cdc_puts(" DCDC1=");
    usb_cdc_put_hex32(DCDC_REG1);
    usb_cdc_puts(" DCDC2=");
    usb_cdc_put_hex32(DCDC_REG2);
    usb_cdc_puts(" DCDC3=");
    usb_cdc_put_hex32(DCDC_REG3);
    usb_cdc_puts("\r\n");
}

static void nvm_diag_readonly(void);   /* defined after the NVM section */
static void nvm_diag_write_test(void); /* console-only write experiment */
static void nvm_diag_bee_enable(void); /* console-only BEE enable probe */

static void handle_z_cmd(const char *line) {
    const char *p = line + 1;
    uint32_t m = 0u;
    if (parse_dec_tok(&p, &m) < 0 || m < 1u || m > 4u) {
        usb_cdc_puts("Z ERR usage: z <1..4> (sleep now) or Z <1..4> (set default)\r\n");
        return;
    }
    if (line[0] == 'Z') {
        g_sleep_mode = (uint8_t)m;
        usb_cdc_puts("DEFAULT SLEEP MODE=");
        usb_cdc_put_u32(m);
        usb_cdc_puts("\r\n");
    } else {
        g_req_sleep_mode = (uint8_t)m;
    }
}

static void handle_led_cmd(const char *line) {
    const char *p = line + 1;
    uint32_t level = 0u;
    if (parse_dec_tok(&p, &level) < 0 || level >= LED_LEVEL_COUNT) {
        usb_cdc_puts("LED ERR usage: l <0..4> (off,10,25,50,100 percent)\r\n");
        return;
    }
    g_req_led_level = (uint8_t)level;
}

static void nvm_diag_flush(void);
static void bee_reset_and_ctr_nonce(int variant);
static void nvm_diag_enter_sdp(void);

static void nvm_diag_kvs_ecb(uint32_t *sum_out, uint32_t *len_out, int dump);

static void nvm_diag_dump_kvs(void) {
    uint32_t sum = 0u, len = 0u;
    nvm_diag_kvs_ecb(&sum, &len, 1);
    usb_cdc_puts("KSUM=0x");
    usb_cdc_put_hex32(sum);
    usb_cdc_puts(" LEN=");
    usb_cdc_put_u32(len);
    usb_cdc_puts("\r\n");
    nvm_diag_flush();
}

static void nvm_diag_dump_bl(void);
static void nvm_diag_dump_rom(void);
static void nvm_diag_status_reg(void);
static void nvm_diag_lut(void);
static void nvm_diag_test_bump(void);
static void nvm_diag_status(void);
static void nvm_diag_reboot(void);

static void hall_probe_poll(void) {
    static char cmd_buf[48];
    static uint32_t cmd_len = 0u;
    static int in_line = 0;
    uint8_t ch = 0u;
    while (usb_cdc_getc(&ch) == 0) {
        if (in_line) {
            if (ch == '\r' || ch == '\n') {
                cmd_buf[cmd_len] = '\0';
                in_line = 0;
                cmd_len = 0u;
                if (cmd_buf[0] == 'w') {
                    handle_w_cmd(cmd_buf);
                } else if (cmd_buf[0] == 'm') {
                    handle_m_cmd(cmd_buf);
                } else if (cmd_buf[0] == 'z' || cmd_buf[0] == 'Z') {
                    handle_z_cmd(cmd_buf);
                } else if (cmd_buf[0] == 'l') {
                    handle_led_cmd(cmd_buf);
                }
            } else if (cmd_len + 1u < sizeof(cmd_buf)) {
                cmd_buf[cmd_len++] = (char)ch;
            }
            continue;
        }
        if (ch == 'w' || ch == 'm' || ch == 'z' || ch == 'Z' || ch == 'l') {
            cmd_buf[0] = (char)ch;
            cmd_len = 1u;
            in_line = 1;
        } else if (ch == 'b') {
            bq2742x_wake_pulse();
            delay_cycles(500000u);
            i2c_ensure_bus(0u);
            battery_poll_and_update(1);
            sleep_log_last();
        } else if (ch == 'c') {
            g_req_reconnect = 1u;
        } else if (ch == 'x') {
            g_req_profile_toggle = 1u;
        } else if (ch == 'B') {
            nvm_diag_readonly();
        } else if (ch == 'W') {
            if (!tournament_locked())
                nvm_diag_write_test();
        } else if (ch == 'E') {
            nvm_diag_bee_enable();
        } else if (ch == 'D') {
            nvm_diag_dump_bl();
        } else if (ch == 'K') {
            nvm_diag_dump_kvs();
        } else if (ch == 'S') {
            if (!tournament_locked())
                nvm_diag_enter_sdp();
        } else if (ch == 'R') {
            nvm_diag_dump_rom();
        } else if (ch == 'T') {
            if (!tournament_locked())
                nvm_diag_test_bump();
        } else if (ch == 'N') {
            nvm_diag_status();
        } else if (ch == 'Y') {
            nvm_diag_reboot();
        } else if (ch == 'Q') {
            nvm_diag_status_reg();
        } else if (ch == 'L') {
            nvm_diag_lut();
        } else if (ch == 'v') {
            g_req_pair_reset = 1u;
#if STADIA_XBOX_AUDIO_PROBE
        } else if (ch == 'j') {
#if STADIA_MODE_DIAG
            const char *mode;
            switch (g_controller_profile) {
            case PROFILE_SWITCH:
                mode = "Switch Pro";
                break;
            case PROFILE_XBOX:
                mode = "Xbox Classic";
                break;
            case PROFILE_STADIA:
                mode = "Stadia Classic";
                break;
            case PROFILE_STADIA_BLE:
                mode = g_xbox_ble ? "Xbox BLE" : "Stadia BLE";
                break;
            case PROFILE_DS:
                mode = "DualSense";
                break;
            default:
                mode = "Unknown";
                break;
            }
            usb_cdc_puts("MODE=");
            usb_cdc_puts(mode);
            usb_cdc_puts("\r\n");
#if STADIA_A16
            usb_cdc_puts("USB in=");
            usb_cdc_put_u32(wired_in_count);
            usb_cdc_puts(" out=");
            usb_cdc_put_u32(wired_out_count);
            usb_cdc_puts(" invalid=");
            usb_cdc_put_u32(wired_bad);
            usb_cdc_puts(" last=");
            usb_cdc_put_hex8(wired_last_id);
            usb_cdc_puts("/");
            usb_cdc_put_u32(wired_last_len);
            usb_cdc_puts(" audio_alt=");
            usb_cdc_put_u32(wired_alt);
            usb_cdc_puts(" pcm_packets=");
            usb_cdc_put_u32(wired_packets);
            usb_cdc_puts(" drops=");
            usb_cdc_put_u32(wired_drops);
            usb_cdc_puts("\r\n");
#endif
#if STADIA_A15
            if (g_controller_profile == PROFILE_DS) {
                usb_cdc_puts("DS out_ok=");
                usb_cdc_put_u32(ds_fb.ok);
                usb_cdc_puts(" invalid=");
                usb_cdc_put_u32(ds_fb.bad);
                usb_cdc_puts(" motor_cmds=");
                usb_cdc_put_u32(ds_fb.motors);
                usb_cdc_puts(" light_cmds=");
                usb_cdc_put_u32(ds_fb.lights);
                usb_cdc_puts(" player=");
                usb_cdc_put_u32(g_player_index);
                usb_cdc_puts("\r\n");
            }
#endif
#endif
            audio_probe_dump();
#endif
#if STADIA_XBOX_A2DP
        } else if (ch == 'q') {
#if STADIA_JACK_ROUTE
            audio_route_disconnect();
            audio_route_stop_pending();
#endif
            a2dp_clear_stream();
            if (g_a2dp.state == A2DP_STREAMING)
                g_a2dp.state = A2DP_OPEN;
            usb_cdc_puts("AUDIO A3 stopped by console q; pause/play source to restart\r\n");
#endif
#if STADIA_XBOX_AUDIO_TONE
        } else if (ch == 't') {
            audio_tone_command();
#endif
        } else if (ch == 'u') {
            usb_cdc_puts("UX TIMER ready=");
            usb_cdc_put_u32(g_ux_timer_ready);
            usb_cdc_puts(" us=");
            usb_cdc_put_u32(ux_now_us());
            usb_cdc_puts(" CR=");
            usb_cdc_put_hex32(UX_GPT_CR);
            usb_cdc_puts(" PR=");
            usb_cdc_put_hex32(UX_GPT_PR);
            usb_cdc_puts("\r\n");
        } else if (ch == 'd') {
            dump_power_regs();
        } else if (ch == 'p') {
            haptics_print_regs("PWM REGS:");
        } else if (ch == 'i') {
            i2c_scan_and_dump();
        } else if (ch == 's') {
            usb_cdc_puts("SWEEP START\r\n");
            for (uint32_t i = 0u; i < 12u; ++i) {
                for (int lvl = 1; lvl >= 0; --lvl) {
                    probe_drive_pin(i, lvl);
                    for (uint32_t w = 0u; w < 100u; ++w) {
                        delay_cycles(120000u);
                        lpuart3_drain_rx();
                        usb_cdc_poll();
                    }
                    probe_print_adc("SWEEP", k_probe_pins[i].name, lvl);
                }
                probe_release_pin(i);
            }
            usb_cdc_puts("SWEEP DONE\r\n");
        } else if (ch == 'r') {
            for (uint32_t i = 0u; i < 12u; ++i) {
                probe_release_pin(i);
            }
            probe_print_adc("PROBE", "ALL", -1);
        } else if ((ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'b')) {
            uint32_t idx = (ch >= 'a') ? (10u + (uint32_t)(ch - 'a')) : (uint32_t)(ch - '0');
            probe_drive_pin(idx, 1);
            delay_cycles(500000u);
            probe_print_adc("PROBE", k_probe_pins[idx].name, 1);
        } else if (ch >= 'A' && ch <= 'L') {
            uint32_t idx = (uint32_t)(ch - 'A');
            probe_drive_pin(idx, 0);
            delay_cycles(500000u);
            probe_print_adc("PROBE", k_probe_pins[idx].name, 0);
        }
    }
}
#else
static void hall_probe_poll(void) {
}
#endif

static void lp5562_set_rgbw(uint32_t base, uint8_t addr, uint8_t r, uint8_t g, uint8_t b,
                            uint8_t w);

/* g_factory_bt_addr{,_valid} live in usb_cdc.h: the USB serial string is
 * built from the factory Bluetooth address. */
static uint8_t g_bt_base_saved = 0u;
static volatile uint8_t g_bt_link_dirty;
static volatile uint16_t g_nvm_save_wait;
static uint32_t g_bt_rx_generation = 0u;

static int bt_boot_and_advertise_once(int has_led, uint32_t i2c_base, uint8_t lp_addr,
                                      int fast_uart) {
#if !STADIA_XBOX_AUDIO_PROBE
    (void)fast_uart;
#endif
    uint8_t evt[32] = {0};
    uint8_t empty_bd[6] = {0};
    bt_hid_init_state(empty_bd);
    DIAG_STATUS->bt_hci_ok = 0u;
    ++g_bt_rx_generation;

    /* Route 24 MHz osc_clk / 1 to UART_CLK_ROOT */
    CCM_CSCDR1 = (CCM_CSCDR1 & ~0x7Fu) | (1u << 6);

    /* BCM43458F BT_REG_ON (GPIO_EMC_34 = GPIO3_20) & BT_DEV_WAKE (GPIO_EMC_41 = GPIO3_27) */
    IOMUXC_GPR_GPR(2) &= ~((1u << 20) | (1u << 27));
    REG32(0x401F809Cu) = 5u;
    REG32(0x401F828Cu) = 0x10B0u;
    REG32(0x401F80B8u) = 5u;
    REG32(0x401F82A8u) = 0x10B0u;
    GPIO_DR(GPIO3_BASE) &= ~((1u << 20) | (1u << 27));
    GPIO_GDIR(GPIO3_BASE) |= (1u << 20) | (1u << 27);

    /* Boot strap (0x6006ec50): drive GPIO_EMC_15 (GPIO4_15 / CTS_B) LOW during BT_REG_ON */
    IOMUXC_GPR_GPR(3) &= ~(1u << 15);
    REG32(0x401F8050u) = 5u;
    REG32(0x401F8240u) = 0x10B0u;
    GPIO_DR(GPIO4_BASE) &= ~(1u << 15);
    GPIO_GDIR(GPIO4_BASE) |= (1u << 15);

    /* Hold BT_REG_ON low ~50 ms, then drive BT_REG_ON high for ~50 ms */
    delay_cycles(5000000u);
    GPIO_DR(GPIO3_BASE) |= (1u << 20);
    delay_cycles(5000000u);

    /* Release strap (0x6006ec90): switch GPIO_EMC_15 to ALT2 (LPUART3_CTS_B) */
    GPIO_GDIR(GPIO4_BASE) &= ~(1u << 15);
    REG32(0x401F8050u) = 2u; /* CTS_B */
    REG32(0x401F8534u) = 0u; /* LPUART3_CTS_B_SELECT_INPUT */
    REG32(0x401F8240u) = 0x10B0u;

    /* Configure remaining LPUART3 pins: GPIO_EMC_13 (TX), 14 (RX), 16 (RTS_B) ALT2 */
    REG32(0x401F8048u) = 2u; /* TX */
    REG32(0x401F853Cu) = 1u; /* LPUART3_TX_SELECT_INPUT */
    REG32(0x401F8238u) = 0x10B0u;
    REG32(0x401F804Cu) = 2u; /* RX */
    REG32(0x401F8538u) = 1u; /* LPUART3_RX_SELECT_INPUT */
    REG32(0x401F823Cu) = 0xF0B0u;
    REG32(0x401F8054u) = 2u; /* RTS_B */
    REG32(0x401F8244u) = 0x10B0u;

    /* Reset and initialize LPUART3: 24 MHz / (16 * 13) = 115384 baud, RXRTSE, FIFO enabled */
    LPUART_GLOBAL(LPUART3_BASE) = (1u << 1);
    delay_cycles(1000u);
    LPUART_GLOBAL(LPUART3_BASE) = 0u;

    uint32_t baud_reg = (15u << 24) | 13u;
    LPUART_BAUD(LPUART3_BASE) = baud_reg;
    LPUART_MODIR(LPUART3_BASE) = (1u << 3); /* RXRTSE at +0x24 */
    LPUART_FIFO(LPUART3_BASE) = 0xC088u;    /* TXFLUSH | RXFLUSH | TXFE | RXFE at +0x28 */
    LPUART_STAT(LPUART3_BASE) = 0xC01FC000u;
    LPUART_CTRL(LPUART3_BASE) = (1u << 19) | (1u << 18); /* TE | RE */
    delay_cycles(2000000u);

    while (LPUART_STAT(LPUART3_BASE) & (1u << 21)) {
        (void)LPUART_DATA(LPUART3_BASE);
    }
    LPUART_STAT(LPUART3_BASE) = 0xC01FC000u;
    g_rx_head = g_rx_tail = 0u;
    DIAG_STATUS->bt_uart_baud_reg = baud_reg;

    /* 1. Initial HCI_Reset */
    if (hci_send_cmd(0x0C03u, 0, 0u, evt, sizeof(evt)) != 0) {
        return 0;
    }

    /* 2. Broadcom Download_Minidriver (0xFC2E) + 228 HCD packets */
    if (hci_send_cmd(0xFC2Eu, 0, 0u, evt, sizeof(evt)) != 0) {
        return 0;
    }
    delay_cycles(5000000u);

    uint32_t pos = 0u;
    uint32_t pkt = 0u;
    while (pos + 3u <= k_bcm43458f_hcd_len) {
        uint16_t op = (uint16_t)k_bcm43458f_hcd[pos] | ((uint16_t)k_bcm43458f_hcd[pos + 1u] << 8);
        uint8_t plen = k_bcm43458f_hcd[pos + 2u];
        if (pos + 3u + plen > k_bcm43458f_hcd_len) {
            return 0;
        }
        if (hci_send_cmd(op, &k_bcm43458f_hcd[pos + 3u], plen, evt, sizeof(evt)) != 0) {
            return 0;
        }
        pos += 3u + plen;
        ++pkt;
        if (has_led && (pkt & 15u) == 0u) {
            uint8_t g = (pkt & 16u) ? 0x80u : 0x00u;
            lp5562_set_rgbw(i2c_base, lp_addr, 0x00u, g, 0x00u, 0x00u);
        }
    }

    /* 3. Wait ~250 ms after Launch_RAM, then post-patch HCI_Reset */
    delay_cycles(25000000u);
    while (LPUART_STAT(LPUART3_BASE) & (1u << 21)) {
        (void)LPUART_DATA(LPUART3_BASE);
    }
    LPUART_STAT(LPUART3_BASE) = 0xC01FC000u;

    if (hci_send_cmd(0x0C03u, 0, 0u, evt, sizeof(evt)) != 0) {
        return 0;
    }

#if STADIA_XBOX_AUDIO_PROBE
    /* 1.5 Mbaud HCI UART for every Bluetooth profile, not only audio ones:
     * at 115200 a single ACL report costs ~1 ms of wire time and input,
     * rumble and SDP all queue behind each other. The caller retries the
     * whole bootstrap at 115200 if the switch or its verification fails. */
    if (fast_uart && !audio_probe_fast_uart())
        return 0;
    if (profile_has_audio(g_controller_profile))
        audio_probe_query_radio();
#endif

    /* Separate RAM-only Bluetooth identities avoid cached SDP descriptors from
     * the other profile. 0xfc01 is Broadcom Write_BD_ADDR (also used by Linux
     * btbcm). Read it back; do not silently advertise the wrong identity. */
    uint8_t bd[6];
    if (hci_send_cmd(0x1009u, 0, 0u, evt, sizeof(evt)) != 0 || evt[1] < 10u)
        return 0;
    if (!g_factory_bt_addr_valid) {
        for (uint32_t i = 0u; i < 6u; ++i)
            g_factory_bt_addr[i] = evt[6u + i];
        g_factory_bt_addr_valid = 1u;
    }
    if (!g_bt_base_saved)
        g_bt_link_dirty = 1u; /* persist the BT base address */
    profile_bt_address(g_factory_bt_addr, g_controller_profile, bd);
    uint8_t same = 1u;
    for (uint32_t i = 0u; i < 6u; ++i)
        if (evt[6u + i] != bd[i])
            same = 0u;
    if (!same) {
        if (hci_send_cmd(0xFC01u, bd, 6u, evt, sizeof(evt)) != 0)
            return 0;
        if (hci_send_cmd(0x1009u, 0, 0u, evt, sizeof(evt)) != 0 || evt[1] < 10u)
            return 0;
        for (uint32_t i = 0u; i < 6u; ++i)
            if (evt[6u + i] != bd[i])
                return 0;
    }

    /* 4. Unmask all HCI events (including SSP 0x31..0x36), then set CoD, Name, EIR, SSP, Scan */
    static const uint8_t evt_mask[8] = {0xFFu, 0xFFu, 0xFFu, 0xFFu, 0xFFu, 0xFFu, 0xFFu, 0x3Fu};
    (void)hci_send_cmd(0x0C01u, evt_mask, 8u, evt, sizeof(evt));
#if STADIA_BLE_PROFILE
    if (g_controller_profile == PROFILE_STADIA_BLE) {
        /* Disable Classic discovery; LE public address configured independently. */
        if (!g_ux_timer_ready)
            return 0;
        uint8_t off = 0;
        if (hci_send_cmd(0x0c1a, &off, 1, evt, sizeof(evt)))
            return 0;
        uint8_t le_host[] = {1, 0};
        if (hci_send_cmd(0x0c6d, le_host, 2, evt, sizeof(evt)))
            return 0;
        if (hci_send_cmd(0x2003, 0, 0, evt, sizeof(evt)) || evt[1] < 12u)
            return 0;
        uint8_t mask[8] = {0x1f, 0, 0, 0, 0, 0, 0, 0};
#if STADIA_BLE_SC
        mask[0] |= 0x80u;
        mask[1] |= 1u; /* P256 Public Key Complete / DHKey Complete */
#endif
        if (hci_send_cmd(0x2001, mask, 8, evt, sizeof(evt)))
            return 0;
        if (hci_send_cmd(0x2002, 0, 0, evt, sizeof(evt)))
            return 0;
        /* LE Read Buffer Size: zero means controller shares BR/EDR buffers. */
        uint16_t packet_bytes = 0;
        if (evt[1] >= 7u && evt[8]) {
            g_acl_limit = evt[8] < 8u ? evt[8] : 8u;
            packet_bytes = ble_u16(evt + 6);
        } else {
            audio_probe_query_radio();
            if (!g_audio_probe.buffers_valid)
                return 0;
            packet_bytes = g_audio_probe.acl_bytes;
        }
        if (packet_bytes < 27u)
            return 0;
        g_ble_hci_bytes = packet_bytes > 251u ? 251u : packet_bytes;
        g_ble_att_max = packet_bytes >= 68u ? 64u : (uint16_t)(packet_bytes - 4u);
        uint8_t params[15] = {0xa0, 0, 0xa0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0};
        if (hci_send_cmd(0x2006, params, 15, evt, sizeof(evt)))
            return 0;
        uint8_t adv[32];
        ble_adv_data(adv);
        if (hci_send_cmd(0x2008, adv, 32, evt, sizeof(evt)))
            return 0;
        uint8_t on = 1;
        bt_hid_init_state(bd);
#if STADIA_BLE_SC
        (void)on;
        ble_sc_boot(); /* advertise after async P-256 command completes/fails */
#else
        if (hci_send_cmd(0x200a, &on, 1, evt, sizeof(evt)))
            return 0;
#endif
        DIAG_STATUS->bt_hci_ok = 1;
        return 1;
    }
#endif

#if STADIA_XBOX_A2DP
    const uint8_t cod[3] = {0x08u, 0x25u, profile_has_audio(g_controller_profile) ? 0x24u : 0u};
#else
    static const uint8_t cod[3] = {0x08u, 0x25u, 0x00u};
#endif
    if (hci_send_cmd(0x0C24u, cod, 3u, evt, sizeof(evt)) != 0) {
        return 0;
    }

    uint8_t name_buf[248];
    const char *k_name = controller_profile_name();
    uint32_t name_len = 0u;
    while (k_name[name_len])
        ++name_len;
    for (uint32_t i = 0u; i < sizeof(name_buf); ++i) {
        name_buf[i] = (i < name_len) ? (uint8_t)k_name[i] : 0u;
    }
    if (hci_send_cmd(0x0C13u, name_buf, 248u, evt, sizeof(evt)) != 0) {
        return 0;
    }

    static const uint8_t inq_mode = 0x02u; /* Inquiry with RSSI + EIR */
    (void)hci_send_cmd(0x0C45u, &inq_mode, 1u, evt, sizeof(evt));

    uint8_t eir[241];
    for (uint32_t i = 0u; i < sizeof(eir); ++i) {
        eir[i] = 0u;
    }
    /* eir[0] = FEC_Required (0); AD1: Complete Local Name "Pro Controller" (len 15); AD2: HID 0x1124 */
    eir[1] = (uint8_t)(name_len + 1u);
    eir[2] = 0x09u;
    for (uint32_t i = 0u; i < name_len; ++i) {
        eir[3u + i] = (uint8_t)k_name[i];
    }
    eir[3u + name_len] = 3u;
    eir[4u + name_len] = 0x03u;
    eir[5u + name_len] = 0x24u;
    eir[6u + name_len] = 0x11u;
#if STADIA_XBOX_A2DP
    if (profile_has_audio(g_controller_profile)) {
        eir[3u + name_len] = 5u;
        eir[7u + name_len] = 0x0bu;
        eir[8u + name_len] = 0x11u;
    }
#endif
    (void)hci_send_cmd(0x0C52u, eir, 241u, evt, sizeof(evt));

    static const uint8_t ssp_en = 0x01u;
    (void)hci_send_cmd(0x0C56u, &ssp_en, 1u, evt, sizeof(evt));

    /* Enable Role Switch (bit 0) + Sniff Mode (bit 2) in default link policy */
#if STADIA_XBOX_A2DP
    const uint8_t link_pol[2] = {profile_has_audio(g_controller_profile) ? 0x01u : 0x05u, 0u};
#else
    static const uint8_t link_pol[2] = {0x05u, 0x00u};
#endif
    (void)hci_send_cmd(0x080Fu, link_pol, 2u, evt, sizeof(evt));

    static const uint8_t scan_both = 0x03u; /* Inquiry + Page Scan */
    if (hci_send_cmd(0x0C1Au, &scan_both, 1u, evt, sizeof(evt)) != 0) {
        return 0;
    }

    DIAG_STATUS->bt_hci_rx0 = (uint32_t)bd[0] | ((uint32_t)bd[1] << 8) | ((uint32_t)bd[2] << 16) |
                              ((uint32_t)bd[3] << 24);
    DIAG_STATUS->bt_hci_rx1 = (uint32_t)bd[4] | ((uint32_t)bd[5] << 8);
    bt_hid_init_state(bd);
    DIAG_STATUS->bt_hci_ok = 1u;
    return 1;
}

static int bt_boot_and_advertise(int has_led, uint32_t i2c_base, uint8_t lp_addr) {
#if STADIA_XBOX_AUDIO_PROBE
    g_audio_probe = (audio_probe_state_t){0};
    if (bt_boot_and_advertise_once(has_led, i2c_base, lp_addr, 1))
        return 1;
    g_audio_probe.fallback = 1u;
    return bt_boot_and_advertise_once(has_led, i2c_base, lp_addr, 0);
#endif
    return bt_boot_and_advertise_once(has_led, i2c_base, lp_addr, 0);
}

static void hci_send_cmd_nb(uint16_t opcode, const uint8_t *params, uint8_t len) {
    lpuart3_putc(0x01u);
    lpuart3_putc((uint8_t)(opcode & 0xFFu));
    lpuart3_putc((uint8_t)(opcode >> 8));
    lpuart3_putc(len);
    for (uint8_t i = 0u; i < len; ++i) {
        lpuart3_putc(params[i]);
    }
}

static void log_hci_pkt(const char *tag, const uint8_t *buf, uint32_t len) {
    if (!g_usb_cfg || !g_usb_dtr) {
        return;
    }
    /* Redact 16-byte Link Key payload in HCI_Link_Key_Notification (0x18) */
    if (tag[0] == 'H' && len >= 25u && buf[0] == 0x18u) {
        usb_cdc_puts(tag);
        for (uint32_t i = 0u; i < 8u; ++i) {
            usb_cdc_puts(" ");
            usb_cdc_put_hex8(buf[i]);
        }
        usb_cdc_puts(" [KEY-REDACTED] ");
        usb_cdc_put_hex8(buf[24]);
        usb_cdc_puts("\r\n");
        return;
    }
    usb_cdc_puts(tag);
    uint32_t n = (len > 32u) ? 32u : len;
    for (uint32_t i = 0u; i < n; ++i) {
        usb_cdc_puts(" ");
        usb_cdc_put_hex8(buf[i]);
    }
    if (len > n) {
        usb_cdc_puts(" ...");
    }
    usb_cdc_puts("\r\n");
}

/* RAM-only Link Key cache (up to 4 peers per boot session) */
typedef struct {
    uint8_t valid;
    uint8_t bd_addr[6];
    uint8_t link_key[16];
} bt_link_key_t;

static bt_link_key_t g_profile_link_keys[PROFILE_COUNT][4];
static uint8_t g_profile_link_key_next[PROFILE_COUNT];
static uint8_t g_profile_last_peer_bd[PROFILE_COUNT][6];
static uint8_t g_profile_last_peer_valid[PROFILE_COUNT];
#define g_link_keys (g_profile_link_keys[g_controller_profile])
#define g_link_key_next (g_profile_link_key_next[g_controller_profile])
#define g_last_peer_bd (g_profile_last_peer_bd[g_controller_profile])
#define g_last_peer_valid (g_profile_last_peer_valid[g_controller_profile])

/* Host-slot last-peer mirrors. g_profile_last_peer_* / ble_store last-peer
 * always hold the *selected slot's* peer for the current profile/identity
 * (that is what reconnect, disconnect and reset read), while the legacy
 * slot-1 values are kept aside here so an NVM capture never persists a
 * dedicated slot's peer as the legacy one. Ownership is tracked so a
 * profile/slot switch can stash the mirror back to its own context. */
static host_slot_led_t g_host_led;
static uint8_t g_host_mirror_profile, g_host_mirror_ble;
static uint8_t g_host_legacy_last_valid, g_host_legacy_last_bd[6];
static uint8_t g_host_legacy_ble_valid, g_host_legacy_ble_type, g_host_legacy_ble_peer[6];
static void host_mirrors_stash(void) {
    uint8_t profile = g_host_mirror_profile;
    uint8_t slot = profile < HOST_CLASSIC_CONTEXTS ? g_host_slot_classic[profile] : 0u;
    if (slot && profile < PROFILE_COUNT) {
        g_host_last_classic_valid[profile][slot - 1u] = g_profile_last_peer_valid[profile];
        for (unsigned i = 0; i < 6; i++) {
            g_host_last_classic[profile][slot - 1u][i] = g_profile_last_peer_bd[profile][i];
            g_profile_last_peer_bd[profile][i] = g_host_legacy_last_bd[i];
        }
        g_profile_last_peer_valid[profile] = g_host_legacy_last_valid;
    }
#if STADIA_XBOX_BLE
    uint8_t ble_id = g_host_mirror_ble ? 1u : 0u;
    uint8_t ble_slot = g_host_slot_ble[ble_id];
    if (ble_slot) {
        g_host_last_ble_valid[ble_id][ble_slot - 1u] = ble_store[ble_id].valid;
        g_host_last_ble_type[ble_id][ble_slot - 1u] = ble_store[ble_id].type;
        for (unsigned i = 0; i < 6; i++) {
            g_host_last_ble[ble_id][ble_slot - 1u][i] = ble_store[ble_id].peer[i];
            ble_store[ble_id].peer[i] = g_host_legacy_ble_peer[i];
        }
        ble_store[ble_id].valid = g_host_legacy_ble_valid;
        ble_store[ble_id].type = g_host_legacy_ble_type;
    }
#endif
}
static void host_mirrors_load(void) {
    uint8_t profile = g_controller_profile;
    g_host_mirror_profile = profile;
    g_host_mirror_ble = g_xbox_ble ? 1u : 0u;
    if (profile >= PROFILE_COUNT)
        return;
    g_host_legacy_last_valid = g_profile_last_peer_valid[profile];
    for (unsigned i = 0; i < 6; i++)
        g_host_legacy_last_bd[i] = g_profile_last_peer_bd[profile][i];
    uint8_t slot = profile < HOST_CLASSIC_CONTEXTS ? g_host_slot_classic[profile] : 0u;
    if (slot) {
        g_profile_last_peer_valid[profile] = g_host_last_classic_valid[profile][slot - 1u];
        for (unsigned i = 0; i < 6; i++)
            g_profile_last_peer_bd[profile][i] = g_host_last_classic[profile][slot - 1u][i];
    }
#if STADIA_XBOX_BLE
    uint8_t ble_id = g_host_mirror_ble;
    g_host_legacy_ble_valid = ble_store[ble_id].valid;
    g_host_legacy_ble_type = ble_store[ble_id].type;
    for (unsigned i = 0; i < 6; i++)
        g_host_legacy_ble_peer[i] = ble_store[ble_id].peer[i];
    uint8_t ble_slot = g_host_slot_ble[ble_id];
    if (ble_slot) {
        ble_store[ble_id].valid = g_host_last_ble_valid[ble_id][ble_slot - 1u];
        ble_store[ble_id].type = g_host_last_ble_type[ble_id][ble_slot - 1u];
        for (unsigned i = 0; i < 6; i++)
            ble_store[ble_id].peer[i] = g_host_last_ble[ble_id][ble_slot - 1u][i];
    }
#endif
}
static void host_mirrors_refresh(void) {
    host_mirrors_stash();
    host_mirrors_load();
}
/* Copy the live mirrors into the per-slot store without disturbing them,
 * so nvm_capture can persist both the legacy and dedicated last peers. */
static void host_mirrors_sync(void) {
    uint8_t profile = g_host_mirror_profile;
    uint8_t slot = profile < HOST_CLASSIC_CONTEXTS ? g_host_slot_classic[profile] : 0u;
    if (slot && profile < PROFILE_COUNT) {
        g_host_last_classic_valid[profile][slot - 1u] = g_profile_last_peer_valid[profile];
        for (unsigned i = 0; i < 6; i++)
            g_host_last_classic[profile][slot - 1u][i] = g_profile_last_peer_bd[profile][i];
    }
#if STADIA_XBOX_BLE
    uint8_t ble_id = g_host_mirror_ble ? 1u : 0u;
    uint8_t ble_slot = g_host_slot_ble[ble_id];
    if (ble_slot) {
        g_host_last_ble_valid[ble_id][ble_slot - 1u] = ble_store[ble_id].valid;
        g_host_last_ble_type[ble_id][ble_slot - 1u] = ble_store[ble_id].type;
        for (unsigned i = 0; i < 6; i++)
            g_host_last_ble[ble_id][ble_slot - 1u][i] = ble_store[ble_id].peer[i];
    }
#endif
}
static int host_slot_occupied(void) {
    uint8_t slot = host_current_slot();
    if (!slot)
        return bt_link_key_count() > 0u;
    if (g_controller_profile == PROFILE_STADIA_BLE)
        return g_ble_bonds[slot].valid;
    return g_link_keys[slot].valid;
}

/* ---- Persistent record: profile + link keys + BLE bonds ------------------
 * Written to the unused tail of slot A (see nvm_flash.h).  Everything here is
 * fail-safe: a bad magic/CRC leaves RAM defaults untouched, and a failed
 * write only costs persistence, never the boot. */
#include "nvm_flash.h"

#define NVM_MAGIC 0x32445453u /* "STD2" */
#define NVM_VERSION 1u

/* SNVS low-power general purpose registers: battery/RTC domain, so a value
 * can survive a PMIC power-off.  Only a few words are available, which is
 * enough for the last used profile (not for link keys). */
#define SNVS_LPGPR0 REG32(0x400D4100u)
#define SNVS_LPGPR1 REG32(0x400D4104u)
#define SNVS_MAGIC 0x534E5631u /* "SNV1" */

static void nvm_snvs_save(uint8_t profile) {
    SNVS_LPGPR1 = (uint32_t)profile;
    SNVS_LPGPR0 = SNVS_MAGIC;
}

static int nvm_snvs_load(uint8_t *profile) {
    if (SNVS_LPGPR0 != SNVS_MAGIC)
        return -1;
    uint32_t p = SNVS_LPGPR1;
    if (p >= (uint32_t)PROFILE_COUNT)
        return -2;
    *profile = (uint8_t)p;
    return 0;
}

static int nvm_snvs_rc = -99;

/* The BootROM flash driver is NOT usable from an XIP application on this part:
 * init() reconfigures FlexSPI underneath the running image and hangs the core.
 * Persistence therefore stays disabled; only the harmless raw path remains. */
#ifndef STADIA_NVM_ENABLE
#define STADIA_NVM_ENABLE 1
#endif

/* Raw FlexSPI write executed from DTCM (see nvm_flash.h). */
/* ---- ROM FLEXSPI-NOR driver (version 1.5.0) ------------------------- *
 * BootROM publishes a driver tree at *(0x0020001C); entry [4] is the
 * FLEXSPINOR driver {version, init, program, erase_all, erase, read,
 * clear_cache, update_lut, cmd_xfer, get_config}.  The mask ROM never
 * configures BEE, but this driver is exactly what the stock app and the
 * USB flashloader use to erase/program NOR.  We only call erase/program
 * with the FCB at 0x60000000 as flexspi_nor_config_t (never init). */
typedef struct {
    uint32_t version;
    int (*init)(uint32_t, void *);
    int (*program)(uint32_t, void *, uint32_t, const void *);
    int (*erase_all)(uint32_t, void *);
    int (*erase)(uint32_t, void *, uint32_t, uint32_t);
    int (*read)(uint32_t, void *, uint32_t *, uint32_t, uint32_t);
    void (*clear_cache)(uint32_t);
    int (*update_lut)(uint32_t, uint32_t, const uint32_t *, uint32_t);
    int (*cmd_xfer)(uint32_t, void *);
    int (*get_config)(uint32_t, void *, void *);
} nvm_fspi_drv_t;

static uint32_t g_nvm_page[64]; /* one 256-byte program page */

static nvm_fspi_drv_t *nvm_rom_drv(void) {
    const uint32_t *tree = *(const uint32_t *const *)0x0020001Cu;
    nvm_fspi_drv_t *d;
    if (!tree)
        return 0;
    d = (nvm_fspi_drv_t *)tree[4];
    if (!d || d->version != 0x00010500u)
        return 0;
    return d;
}

static int nvm_rom_write(uint32_t addr, const void *data, uint32_t len) {
    nvm_fspi_drv_t *d = nvm_rom_drv();
    const uint8_t *src = (const uint8_t *)data;
    uint32_t start = addr & 0x00FFFFFFu; /* driver wants flash offset */
    void *cfg = (void *)0x60000000u;     /* FCFB == flexspi_nor_config_t */
    int rc;
    if (!d)
        return -1;
    if (len == 0u || len > 0x1000u)
        return -1;
    rc = d->erase(0u, cfg, start, 0x1000u);
    if (rc != 0)
        return -2;
    for (uint32_t off = 0u; off < len; off += 256u) {
        uint32_t chunk = len - off;
        if (chunk > 256u)
            chunk = 256u;
        for (uint32_t i = 0u; i < 64u; ++i)
            g_nvm_page[i] = 0xFFFFFFFFu;
        for (uint32_t i = 0u; i < chunk; ++i) {
            uint32_t w = i >> 2, b = (i & 3u) * 8u;
            g_nvm_page[w] = (g_nvm_page[w] & ~(0xFFu << b)) | ((uint32_t)src[off + i] << b);
        }
        rc = d->program(0u, cfg, start + off, g_nvm_page);
        if (rc != 0)
            return -3;
    }
    return 0;
}

static int nvm_write_blob(const void *data, uint32_t len) {
    int rc = nvm_rom_write(NVM_SECTOR_ADDR, data, len);
    if (rc == 0)
        return 0;
    int we = nvm_find_seq(0x06u);
    int er = nvm_find_erase_seq();
    int pg = nvm_find_program_seq();
    int ws = nvm_find_seq(0x01u);
    if (er < 0 || pg < 0) {
        nvm_install_lut();
        er = nvm_find_erase_seq();
        pg = nvm_find_program_seq();
    }
    if (we < 0 || er < 0 || pg < 0)
        return -1;
    return nvm_hw_write((uint32_t)we, (uint32_t)er, (uint32_t)pg, (ws < 0) ? 0u : (uint32_t)ws,
                        (const uint8_t *)data, len);
}

typedef struct {
    uint32_t magic, version, profile_count;
    uint8_t profile, xbox_ble, pad[2];
    uint8_t key_next[PROFILE_COUNT];
    uint8_t last_peer[PROFILE_COUNT][6];
    uint8_t last_valid[PROFILE_COUNT];
    bt_link_key_t keys[PROFILE_COUNT][4];
    struct {
        uint8_t next, valid, type, peer[6];
        ble_bond_t bonds[4];
    } ble[2];
    uint32_t crc;
    /* Appended after the CRC so old blobs remain valid. */
    uint8_t bt_base[6];
    uint8_t bt_base_valid;
    uint8_t pad2;
#if STADIA_A20
    uint32_t tuning_magic;
    uint8_t tuning[A20_BASE_SIZE];
    uint32_t tuning_crc;
    a20_centers_record_t centers;
    /* New extension tail. Old records end before this field. */
    uint32_t profile_tuning_magic;
    uint8_t profile_tuning[PROFILE_COUNT][A20_BASE_SIZE];
    uint32_t profile_tuning_crc;
    /* Tuning extension (keys 25..), stick range calibration and global
     * options. Each record has its own magic and CRC; older blobs end before
     * them and read as erased flash, which falls back to defaults. */
    uint32_t profile_ext_magic;
    uint8_t profile_ext[PROFILE_COUNT][A20_EXT_SIZE];
    uint32_t profile_ext_crc;
    a20_range_record_t range;
    uint32_t options_magic;
    uint8_t options, options_pad[3];
    uint32_t options_crc;
    /* Canonical tail order: tuning schema v2 first, then macros (MAC1),
     * then host slots (HST1, below). Each record is versioned with its
     * own magic so a future schema can be told apart instead of guessed.
     * Blobs written before a record end before it and read as erased
     * flash, which migrates to defaults / empty slots; nvm_apply also
     * relocates a MAC1 (and an HST1 right after it) written by an image
     * that had no v2 record. The alignment gap between profile_v2_crc
     * and macro_magic (0 or 2 bytes, by PROFILE_COUNT) is written as
     * zeroes. */
    uint32_t profile_v2_magic;
    uint8_t profile_v2_version, profile_v2_size, profile_v2_pad[2];
    uint8_t profile_v2[PROFILE_COUNT][A20_V2_SIZE];
    uint32_t profile_v2_crc;
    /* Macro slots: own versioned tail, one CRC per slot. Older blobs end
     * before this record and read as erased flash, which is empty slots. */
    uint32_t macro_magic;
    uint8_t macro_version, macro_pad[3];
    macro_slot_t macros[MACRO_SLOTS];
#endif
    /* Host slots: own versioned tail after macros. Older blobs end
     * before this record and read as erased flash = slot 1 everywhere,
     * existing keys/bonds untouched. Downgrading to older firmware
     * keeps the prefix (keys/bonds) valid; its next save drops this
     * tail, so slot selection resets but no bond is lost. */
    host_slot_record_t host_slots;
} nvm_blob_t;
_Static_assert(sizeof(nvm_blob_t) <= 4096u, "application settings exceed NVM sector");

static nvm_blob_t g_nvm;
static uint32_t g_nvm_saved_sig;
static uint8_t g_nvm_loaded;
static uint8_t g_nvm_fail;
static int g_nvm_load_rc = -99;
static int g_nvm_last_save_rc = -99;
static uint32_t g_nvm_dbg[4];
#if STADIA_A20
static uint8_t a20_tuning_profile(uint8_t profile, uint8_t xbox_ble);
#endif

static void nvm_capture(void) {
    host_mirrors_sync();
    g_nvm.magic = NVM_MAGIC;
    g_nvm.version = NVM_VERSION;
    g_nvm.profile_count = (uint32_t)PROFILE_COUNT;
    g_nvm.profile = g_controller_profile;
    g_nvm.xbox_ble = (uint8_t)g_xbox_ble;
    g_nvm.pad[0] = g_nvm.pad[1] = 0u;
    for (uint32_t p = 0u; p < PROFILE_COUNT; ++p) {
        g_nvm.key_next[p] = g_profile_link_key_next[p];
        g_nvm.last_valid[p] = g_profile_last_peer_valid[p];
        for (uint32_t i = 0u; i < 6u; ++i)
            g_nvm.last_peer[p][i] = g_profile_last_peer_bd[p][i];
        for (uint32_t k = 0u; k < 4u; ++k)
            g_nvm.keys[p][k] = g_profile_link_keys[p][k];
    }
    for (uint32_t s = 0u; s < 2u; ++s) {
        g_nvm.ble[s].next = ble_store[s].next;
        g_nvm.ble[s].valid = ble_store[s].valid;
        g_nvm.ble[s].type = ble_store[s].type;
        for (uint32_t i = 0u; i < 6u; ++i)
            g_nvm.ble[s].peer[i] = ble_store[s].peer[i];
        for (uint32_t k = 0u; k < 4u; ++k)
            g_nvm.ble[s].bonds[k] = ble_store[s].bonds[k];
    }
    /* The live last-peer fields hold the selected slot's peer; persist
     * the legacy slot-1 values in the legacy fields. */
    if (g_host_mirror_profile < PROFILE_COUNT &&
        g_host_mirror_profile < HOST_CLASSIC_CONTEXTS &&
        g_host_slot_classic[g_host_mirror_profile]) {
        g_nvm.last_valid[g_host_mirror_profile] = g_host_legacy_last_valid;
        for (uint32_t i = 0u; i < 6u; ++i)
            g_nvm.last_peer[g_host_mirror_profile][i] = g_host_legacy_last_bd[i];
    }
#if STADIA_XBOX_BLE
    if (g_host_slot_ble[g_host_mirror_ble ? 1u : 0u]) {
        uint32_t s = g_host_mirror_ble ? 1u : 0u;
        g_nvm.ble[s].valid = g_host_legacy_ble_valid;
        g_nvm.ble[s].type = g_host_legacy_ble_type;
        for (uint32_t i = 0u; i < 6u; ++i)
            g_nvm.ble[s].peer[i] = g_host_legacy_ble_peer[i];
    }
#endif
    host_slot_record_capture(&g_nvm.host_slots);
    for (uint32_t i = 0u; i < 6u; ++i)
        g_nvm.bt_base[i] = g_factory_bt_addr[i];
    g_nvm.bt_base_valid = 0x5Au;
    g_nvm.pad2 = 0u;
#if STADIA_A20
    g_nvm.tuning_magic = 0x30325441u;
    for (unsigned i = 0; i < A20_BASE_SIZE; i++)
        g_nvm.tuning[i] = g_a20_committed.tuning[i];
    g_nvm.tuning_crc = nvm_crc32(g_nvm.tuning, A20_BASE_SIZE);
    g_nvm.centers.magic = 0x314c4143u;
    for (unsigned i = 0; i < 4; i++)
        g_nvm.centers.centers[i] = g_a20_committed.centers[i];
    g_nvm.centers.valid = g_a20_committed.centers_valid;
    for (unsigned i = 0; i < 3; i++)
        g_nvm.centers.reserved[i] = 0u;
    g_nvm.centers.crc = nvm_crc32(&g_nvm.centers, (uint32_t)offsetof(a20_centers_record_t, crc));
    g_nvm.profile_tuning_magic = 0x31505441u;
    for (unsigned p = 0; p < PROFILE_COUNT; p++) {
        for (unsigned i = 0; i < A20_BASE_SIZE; i++)
            g_nvm.profile_tuning[p][i] = g_a20_committed_profiles[p][i];
        g_nvm.profile_tuning[p][0] = g_a20_committed.tuning[0];
        for (unsigned i = 0; i < A20_EXT_SIZE; i++)
            g_nvm.profile_ext[p][i] = g_a20_committed_profiles[p][A20_BASE_SIZE + i];
    }
    g_nvm.profile_tuning_crc = nvm_crc32(g_nvm.profile_tuning, sizeof(g_nvm.profile_tuning));
    g_nvm.profile_ext_magic = 0x32505441u;
    g_nvm.profile_ext_crc = nvm_crc32(g_nvm.profile_ext, sizeof(g_nvm.profile_ext));
    a20_range_store(&g_nvm.range, &g_stick_range_committed);
    g_nvm.range.crc = nvm_crc32(&g_nvm.range, (uint32_t)offsetof(a20_range_record_t, crc));
    g_nvm.options_magic = 0x3154504fu;
    g_nvm.options = g_options;
    g_nvm.options_pad[0] = g_nvm.options_pad[1] = g_nvm.options_pad[2] = 0u;
    g_nvm.options_crc = nvm_crc32(&g_nvm.options_magic, 8u);
    g_nvm.profile_v2_magic = 0x33505441u;
    g_nvm.profile_v2_version = 1u;
    g_nvm.profile_v2_size = A20_V2_SIZE;
    g_nvm.profile_v2_pad[0] = g_nvm.profile_v2_pad[1] = 0u;
    for (unsigned p = 0; p < PROFILE_COUNT; p++)
        for (unsigned i = 0; i < A20_V2_SIZE; i++)
            g_nvm.profile_v2[p][i] = g_a20_committed_profiles[p][A20_V1_SIZE + i];
    g_nvm.profile_v2_crc =
        nvm_crc32(&g_nvm.profile_v2_magic,
                  (uint32_t)(offsetof(nvm_blob_t, profile_v2_crc) -
                             offsetof(nvm_blob_t, profile_v2_magic)));
    /* Zero the alignment gap so the blob signature is stable and a
     * canonical blob never looks like an unpadded legacy MAC1 (below). */
    for (uint8_t *gap = (uint8_t *)&g_nvm.profile_v2_crc + sizeof(g_nvm.profile_v2_crc);
         gap < (uint8_t *)&g_nvm.macro_magic; gap++)
        *gap = 0u;
    g_nvm.macro_magic = 0x3143414du; /* "MAC1" */
    g_nvm.macro_version = MACRO_VERSION;
    g_nvm.macro_pad[0] = g_nvm.macro_pad[1] = g_nvm.macro_pad[2] = 0u;
    for (unsigned i = 0; i < MACRO_SLOTS; i++)
        g_nvm.macros[i] = g_macro_slots[i];
#endif
    g_nvm.crc = nvm_crc32(&g_nvm, (uint32_t)offsetof(nvm_blob_t, crc));
}

static void nvm_apply(void) {
#if STADIA_A20
    /* Relocate a MAC1 record written before both tail records existed,
     * to its canonical place after the v2 record; the next save writes
     * the tail in canonical v2 -> MAC1 -> HST1 order. Two legacy
     * layouts: the macro-only image put MAC1 where the v2 record
     * belongs (the v2 check below then sees no v2 magic and migrates
     * to defaults), and the v2-only image preserved MAC1 verbatim right
     * after the v2 CRC, without the alignment gap the typed
     * macro_magic needs when PROFILE_COUNT makes the v2 record end 2
     * bytes short of a 4-byte boundary. An HST1 record right after a
     * legacy MAC1 (the multi-host image had no v2 record) moves with
     * it: the MAC1 copy alone would overwrite it. Copy backwards: the
     * ranges overlap. */
    {
        uint8_t *tail = (uint8_t *)&g_nvm.profile_v2_magic;
        unsigned macro_off =
            (unsigned)(offsetof(nvm_blob_t, macro_magic) - offsetof(nvm_blob_t, profile_v2_magic));
        unsigned v2_bytes = (unsigned)(offsetof(nvm_blob_t, profile_v2_crc) -
                                       offsetof(nvm_blob_t, profile_v2_magic)) +
                            (unsigned)sizeof(g_nvm.profile_v2_crc);
        unsigned macro_bytes = 8u + MACRO_SLOTS * MACRO_SLOT_BYTES;
        unsigned legacy_off = macro_off; /* == canonical: nothing to move */
        if (tail[0] == 'M' && tail[1] == 'A' && tail[2] == 'C' && tail[3] == '1')
            legacy_off = 0u;
        else if (g_nvm.profile_v2_magic == 0x33505441u && macro_off > v2_bytes &&
                 tail[v2_bytes] == 'M' && tail[v2_bytes + 1u] == 'A' &&
                 tail[v2_bytes + 2u] == 'C' && tail[v2_bytes + 3u] == '1')
            legacy_off = v2_bytes;
        if (legacy_off != macro_off) {
            host_slot_record_t host_rec;
            uint8_t *legacy_host = tail + legacy_off + macro_bytes;
            int have_host = legacy_host[0] == 'H' && legacy_host[1] == 'S' &&
                            legacy_host[2] == 'T' && legacy_host[3] == '1';
            if (have_host)
                memcpy(&host_rec, legacy_host, sizeof(host_rec));
            for (unsigned i = macro_bytes; i-- > 0u;)
                tail[macro_off + i] = tail[legacy_off + i];
            if (legacy_off == 0u) {
                /* The copy overwrote the source tail; drop its magic so
                 * a second apply cannot relocate the shifted bytes
                 * again. */
                g_nvm.profile_v2_magic = 0xFFFFFFFFu;
            } else {
                for (unsigned i = v2_bytes; i < macro_off; i++)
                    tail[i] = 0u;
            }
            if (have_host)
                g_nvm.host_slots = host_rec;
            else
                memset(&g_nvm.host_slots, 0, sizeof(g_nvm.host_slots));
        }
    }
    g_controller_profile = g_nvm.profile < PROFILE_COUNT ? g_nvm.profile : 0u;
#if STADIA_XBOX_BLE
    g_xbox_ble = g_nvm.xbox_ble ? 1u : 0u;
#endif
    if (a20_load(g_nvm.tuning_magic, g_nvm.tuning, g_nvm.tuning_crc,
                 nvm_crc32(g_nvm.tuning, A20_BASE_SIZE))) {
        g_led_level = g_a20_tuning[0];
    }
    int profile_records_ok =
        g_nvm.profile_tuning_magic == 0x31505441u &&
        g_nvm.profile_tuning_crc == nvm_crc32(g_nvm.profile_tuning, sizeof(g_nvm.profile_tuning));
    int ext_records_ok =
        profile_records_ok && g_nvm.profile_ext_magic == 0x32505441u &&
        g_nvm.profile_ext_crc == nvm_crc32(g_nvm.profile_ext, sizeof(g_nvm.profile_ext));
    int v2_records_ok =
        profile_records_ok && g_nvm.profile_v2_magic == 0x33505441u &&
        g_nvm.profile_v2_version == 1u && g_nvm.profile_v2_size == A20_V2_SIZE &&
        g_nvm.profile_v2_crc ==
            nvm_crc32(&g_nvm.profile_v2_magic,
                      (uint32_t)(offsetof(nvm_blob_t, profile_v2_crc) -
                                 offsetof(nvm_blob_t, profile_v2_magic)));
    for (unsigned p = 0; p < PROFILE_COUNT; p++) {
        static const uint8_t defaults[A20_TUNING_SIZE] = {A20_DEFAULT_VALUES};
        uint8_t rec[A20_TUNING_SIZE];
        const uint8_t *src = profile_records_ok ? g_nvm.profile_tuning[p] : g_a20_tuning;
        for (unsigned i = 0; i < A20_BASE_SIZE; i++)
            rec[i] = src[i];
        if (ext_records_ok && a20_ext_valid(g_nvm.profile_ext[p]))
            for (unsigned i = 0; i < A20_EXT_SIZE; i++)
                rec[A20_BASE_SIZE + i] = g_nvm.profile_ext[p][i];
        else
            a20_ext_defaults(rec);
        if (v2_records_ok && a20_v2_valid(g_nvm.profile_v2[p]))
            for (unsigned i = 0; i < A20_V2_SIZE; i++)
                rec[A20_V1_SIZE + i] = g_nvm.profile_v2[p][i];
        else
            a20_v2_defaults(rec);
        const uint8_t *use = a20_valid(rec) ? rec : defaults;
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            g_a20_profile_tuning[p][i] = use[i];
    }
    if (a20_range_load(&g_stick_range_committed, &g_nvm.range,
                       nvm_crc32(&g_nvm.range, (uint32_t)offsetof(a20_range_record_t, crc))))
        g_stick_range = g_stick_range_committed;
    if (g_nvm.options_magic == 0x3154504fu &&
        g_nvm.options_crc == nvm_crc32(&g_nvm.options_magic, 8u))
        g_options = g_nvm.options & STADIA_OPTIONS_MASK;
    /* A slot that fails its CRC or validation is empty; the rest of the
     * configuration is unaffected. */
    for (unsigned i = 0; i < MACRO_SLOTS; i++) {
        if (g_nvm.macro_magic == 0x3143414du && g_nvm.macro_version == MACRO_VERSION &&
            macro_slot_valid(&g_nvm.macros[i]))
            g_macro_slots[i] = g_nvm.macros[i];
        else
            macro_slot_clear(&g_macro_slots[i]);
    }
    g_controller_profile = g_nvm.profile < PROFILE_COUNT ? g_nvm.profile : 0u;
    a20_profile_select(a20_tuning_profile(g_controller_profile, g_xbox_ble));
    g_a20_tuning[0] = g_led_level; /* LED brightness is shared across profiles. */
    g_a20_profile_records_valid = profile_records_ok ? 1u : 0u;
    if (a20_centers_valid(
            &g_nvm.centers,
            nvm_crc32(&g_nvm.centers, (uint32_t)offsetof(a20_centers_record_t, crc))) &&
        g_nvm.centers.valid) {
        for (unsigned i = 0; i < 4; i++)
            g_stick_center_cal[i] = g_nvm.centers.centers[i];
        g_stick_center_calibrated = 1u;
    }
    a20_snapshot_live(&g_a20_committed, g_stick_center_cal, g_stick_center_calibrated);
    a20_profile_store_live(a20_tuning_profile(g_controller_profile, g_xbox_ble));
    for (unsigned p = 0; p < PROFILE_COUNT; p++)
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            g_a20_committed_profiles[p][i] = g_a20_profile_tuning[p][i];
#endif
    if (g_nvm.profile < (uint8_t)PROFILE_COUNT)
        g_controller_profile = g_nvm.profile;
#if STADIA_XBOX_BLE
    g_xbox_ble = g_nvm.xbox_ble ? 1u : 0u;
#endif
    for (uint32_t p = 0u; p < PROFILE_COUNT; ++p) {
        g_profile_link_key_next[p] = g_nvm.key_next[p];
        g_profile_last_peer_valid[p] = g_nvm.last_valid[p];
        for (uint32_t i = 0u; i < 6u; ++i)
            g_profile_last_peer_bd[p][i] = g_nvm.last_peer[p][i];
        for (uint32_t k = 0u; k < 4u; ++k)
            g_profile_link_keys[p][k] = g_nvm.keys[p][k];
    }
    for (uint32_t s = 0u; s < 2u; ++s) {
        ble_store[s].next = g_nvm.ble[s].next;
        ble_store[s].valid = g_nvm.ble[s].valid;
        ble_store[s].type = g_nvm.ble[s].type;
        for (uint32_t i = 0u; i < 6u; ++i)
            ble_store[s].peer[i] = g_nvm.ble[s].peer[i];
        for (uint32_t k = 0u; k < 4u; ++k)
            ble_store[s].bonds[k] = g_nvm.ble[s].bonds[k];
    }
    if (g_nvm.bt_base_valid == 0x5Au) {
        for (uint32_t i = 0u; i < 6u; ++i)
            g_factory_bt_addr[i] = g_nvm.bt_base[i];
        g_factory_bt_addr_valid = 1u;
        g_bt_base_saved = 1u;
    }
    (void)host_slot_record_apply(&g_nvm.host_slots);
    host_mirrors_load();
}

/* CRC of the whole blob with the stored CRC field zeroed. The stored
 * CRC itself still covers only the prefix before it, so existing blobs
 * stay valid; this signature is what change detection compares, and it
 * has to include the tail records (tuning, centers, range, options). */
static uint32_t nvm_blob_signature(const nvm_blob_t *b) {
    const uint8_t *p = (const uint8_t *)b;
    uint32_t crc = 0xFFFFFFFFu;
    for (uint32_t i = 0u; i < (uint32_t)sizeof(*b); ++i) {
        uint8_t byte = p[i];
        if (i >= (uint32_t)offsetof(nvm_blob_t, crc) &&
            i < (uint32_t)offsetof(nvm_blob_t, crc) + 4u)
            byte = 0u;
        crc ^= byte;
        for (uint32_t bit = 0u; bit < 8u; ++bit)
            crc = (crc >> 1) ^ (0xEDB88320u & (0u - (crc & 1u)));
    }
    return ~crc;
}

/* Signature of everything we persist, used to detect real changes. */
static uint32_t nvm_signature(void) {
    nvm_capture();
    return nvm_blob_signature(&g_nvm);
}

static int nvm_load(void) {
    const nvm_blob_t *r = (const nvm_blob_t *)NVM_SECTOR_ADDR;
    for (uint32_t i = 0u; i < 4u; ++i) {
        g_nvm_dbg[i] = ((const volatile uint32_t *)NVM_SECTOR_ADDR)[i];
    }
    if (r->magic != NVM_MAGIC || r->version != NVM_VERSION ||
        r->profile_count != (uint32_t)PROFILE_COUNT) {
        return -1;
    }
    if (r->crc != nvm_crc32(r, (uint32_t)offsetof(nvm_blob_t, crc))) {
        return -2;
    }
    g_nvm = *r;
    nvm_apply();
    g_nvm_loaded = 1u;
    g_nvm_saved_sig = nvm_signature();
    return 0;
}

static int nvm_save(void);
/* Options are saved on their own, without promoting unsaved tuning edits:
 * nvm_capture() writes the committed tuning snapshot, not the live one. */
static int nvm_save_options(void) {
    return nvm_save();
}

static int nvm_save(void) {
#if STADIA_NOR && STADIA_NVM_ENABLE
    nvm_capture();
    uint32_t sig = nvm_blob_signature(&g_nvm);
    int rc = nvm_write_blob(&g_nvm, (uint32_t)sizeof(g_nvm));
    nvm_dcache_invalidate(NVM_SECTOR_ADDR, (uint32_t)sizeof(g_nvm));
    if (rc == 0) {
        const nvm_blob_t *r = (const nvm_blob_t *)NVM_SECTOR_ADDR;
        if (r->crc != g_nvm.crc || nvm_blob_signature(r) != sig)
            rc = -1;
    }
    if (rc == 0)
        g_nvm_saved_sig = sig;
    g_nvm_last_save_rc = rc;
    for (uint32_t i = 0u; i < 4u; ++i) {
        g_nvm_dbg[i] = ((const volatile uint32_t *)NVM_SECTOR_ADDR)[i];
    }
    return rc;
#else
    return -1;
#endif
}

#if STADIA_A20
/* Only OP_SAVE promotes the live values. A failed save restores the previous
 * committed snapshot, so later automatic saves cannot commit pending edits. */
static int nvm_save_a20_user(void) {
    a20_snapshot_t previous = g_a20_committed;
    a20_range_t previous_range = g_stick_range_committed;
    g_stick_range_committed = g_stick_range;
    uint8_t previous_profiles[PROFILE_COUNT][A20_TUNING_SIZE];
    for (unsigned p = 0; p < PROFILE_COUNT; p++)
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            previous_profiles[p][i] = g_a20_committed_profiles[p][i];
    g_a20_tuning[0] = g_led_level;
    a20_profile_store_live(a20_tuning_profile(g_controller_profile, g_xbox_ble));
    a20_snapshot_live(&g_a20_committed, g_stick_center_cal, g_stick_center_calibrated);
    for (unsigned p = 0; p < PROFILE_COUNT; p++)
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            g_a20_committed_profiles[p][i] = g_a20_profile_tuning[p][i];
    int rc = nvm_save();
    if (rc != 0) {
        g_a20_committed = previous;
        g_stick_range_committed = previous_range;
        for (unsigned p = 0; p < PROFILE_COUNT; p++)
            for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
                g_a20_committed_profiles[p][i] = previous_profiles[p][i];
    }
    return rc;
}
/* Calibration is a finished action, not a draft: persist center/range on
 * their own, without promoting unsaved tuning edits (like options). */
static int nvm_save_calibration(void) {
    a20_snapshot_t previous = g_a20_committed;
    a20_range_t previous_range = g_stick_range_committed;
    for (unsigned i = 0; i < 4; i++)
        g_a20_committed.centers[i] = g_stick_center_cal[i];
    g_a20_committed.centers_valid = g_stick_center_calibrated;
    g_stick_range_committed = g_stick_range;
    int rc = nvm_save();
    if (rc != 0) {
        g_a20_committed = previous;
        g_stick_range_committed = previous_range;
    }
    return rc;
}
#endif

/* ---- Vendor HID configuration channel (report 0x10) ------------------ *
 * EP0 only copies bytes into g_hid_cfg_cmd; everything below runs in the
 * main-loop context, so it can touch the profile state and the NVM safely. */
static volatile int8_t g_hid_profile_req = -1;
static volatile uint8_t g_hid_profile_wait;
static volatile uint8_t g_hid_sdp_req;
static volatile uint16_t g_hid_sdp_wait;
static volatile uint8_t g_hid_cfg_from_ble;

#if STADIA_A20
/* Vendor config is intentionally readable without a bond. Mutations require
 * a confirmed retained-bond session or an exact newly saved bond match. */
static uint8_t a20_ui_profile(uint8_t profile, uint8_t xbox_ble) {
    if (profile == PROFILE_SWITCH)
        return 0u;
    if (profile == PROFILE_STADIA_BLE)
        return xbox_ble ? 1u : 3u;
    if (profile == PROFILE_STADIA)
        return 2u;
    if (profile == PROFILE_DS)
        return 4u;
    return 0u;
}
static uint8_t a20_tuning_profile(uint8_t profile, uint8_t xbox_ble) {
    return a20_ui_profile(profile, xbox_ble);
}
static int a20_cfg_ble_paired(void) {
#if STADIA_BLE_PROFILE
    if (!g_ble.connected || !g_ble.encrypted)
        return 0;
    if (g_ble.cfg_retained_bond == 2u)
        return 1;
    if (g_ble.cfg_retained_bond == 1u)
        return 0;
    for (unsigned i = 0; i < 4; i++)
        if (host_slot_entry_visible(host_current_slot(), i,
                                    g_host_dedicated_ble[g_xbox_ble ? 1u : 0u]) &&
            g_ble_bonds[i].valid && g_ble_bonds[i].type == g_ble.type &&
            ble_equal(g_ble_bonds[i].peer, g_ble.peer, 6))
            return 1;
#endif
    return 0;
}

static int a20_has_pending_changes(void) {
    for (unsigned p = 0; p < PROFILE_COUNT; p++)
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            if (g_a20_profile_tuning[p][i] != g_a20_committed_profiles[p][i])
                return 1;
    if (g_led_level != g_a20_committed.tuning[0])
        return 1;
    if (!a20_range_equal(&g_stick_range, &g_stick_range_committed))
        return 1;
    if (!!g_stick_center_calibrated != !!g_a20_committed.centers_valid)
        return 1;
    if (g_stick_center_calibrated)
        for (unsigned i = 0; i < 4; i++)
            if (g_stick_center_cal[i] != g_a20_committed.centers[i])
                return 1;
    return 0;
}
#endif

static int nvm_erase_sector(void) {
    nvm_fspi_drv_t *d = nvm_rom_drv();
    if (!d)
        return -1;
    return d->erase(0u, (void *)0x60000000u, NVM_SECTOR_ADDR & 0x00FFFFFFu, 0x1000u);
}

#if STADIA_A16
static void wired_release(void);
#endif
static void usb_reenumerate(void) {
#if STADIA_A16
    wired_release();
#endif
    g_usb_holdoff = 20000u;
    usb_cdc_suspend();
    for (uint32_t i = 0u; i < 60u; ++i)
        delay_cycles(200000u);
    usb_cdc_init();
    g_usb_holdoff = 20000u;
}

static void hid_cfg_reply(uint8_t op, const uint8_t *payload, uint8_t len, uint8_t status) {
    uint8_t b[64];
    uint8_t x = 0u;
    for (uint32_t i = 0u; i < 64u; ++i)
        b[i] = 0u;
    if (status) {
        b[1] = 0xFFu;
        b[2] = 2u;
        b[3] = status;
        b[4] = op;
    } else {
        b[1] = (uint8_t)(op | 0x80u);
        b[2] = len;
        for (uint32_t i = 0u; i < len && i < 59u; ++i)
            b[3u + i] = payload[i];
    }
    b[0] = HID_CFG_MAGIC;
#if STADIA_A20
    if (op == 0x05u || (op >= 0x20u && op <= 0x30u))
        b[62] = g_a20_transaction;
#endif
    for (uint32_t i = 0u; i < 63u; ++i)
        x ^= b[i];
    b[63] = x;
    for (uint32_t i = 0u; i < 64u; ++i)
        g_hid_cfg_state[i] = b[i];
    if (g_hid_cfg_from_ble) {
        g_hid_cfg_from_ble = 0u;
        ble_cfg_notify((const uint8_t *)g_hid_cfg_state, 64u);
    }
}

/* Drop off the bus and come back so the host reads the descriptors again
 * (debug mode adds or removes the CDC console interfaces). */
static void hid_cfg_poll(void) {
    if (g_ble_bond_dirty || g_bt_link_dirty) {
        g_ble_bond_dirty = 0u;
        g_bt_link_dirty = 0u;
        g_nvm_save_wait = 2000u; /* let USB/BT/audio settle first */
    }
    if (g_nvm_save_wait) {
        if (--g_nvm_save_wait == 0u)
            (void)nvm_save();
    }
    uint8_t c[64], r[59];
    uint8_t op, n, x = 0u;
    if (g_hid_profile_wait)
        g_hid_profile_wait--;
    if (g_usb_restart_req) {
        if (g_usb_restart_wait)
            g_usb_restart_wait--;
        else {
            g_usb_restart_req = 0u;
            usb_reenumerate();
        }
    }
    if (g_hid_sdp_req) {
        if (g_hid_sdp_wait)
            g_hid_sdp_wait--;
        else {
            g_hid_sdp_req = 0u;
            nvm_diag_enter_sdp();
        }
    }
    if (g_ble_cfg_pending) {
        g_ble_cfg_pending = 0u;
        for (uint32_t i = 0u; i < 64u; ++i)
            c[i] = g_ble_cfg_cmd[i];
        g_hid_cfg_from_ble = 1u;
    } else if (g_hid_cfg_cmd_pending) {
        g_hid_cfg_cmd_pending = 0u;
        for (uint32_t i = 0u; i < 64u; ++i)
            c[i] = g_hid_cfg_cmd[i];
        g_hid_cfg_from_ble = 0u;
    } else
        return;
    for (uint32_t i = 0u; i < 63u; ++i)
        x ^= c[i];
    op = c[1];
    n = c[2];
#if STADIA_A20
    g_a20_transaction = c[62];
#endif
    if (c[0] != HID_CFG_MAGIC) {
        hid_cfg_reply(op, 0, 0u, 1u);
        return;
    }
    if (c[63] != x) {
        hid_cfg_reply(op, 0, 0u, 2u);
        return;
    }
    if (n > 59u) {
        hid_cfg_reply(op, 0, 0u, 4u);
        return;
    }
    for (uint32_t i = 0u; i < 59u; ++i)
        r[i] = 0u;
    switch (op) {
#if STADIA_A20
    case 0x20u: {
        /* The identifier lives once, after the marker that host tools scan for. */
        const char *id = stadia_build_stamp + (sizeof(STADIA_BUILD_STAMP_MARKER) - 1u);
        if (n != 0u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        /* Caps: tuning, telemetry, calibration, rumble, per-profile tuning,
         * extended record (0x28/0x29), range calibration, options (0x2A/0x2B),
         * host output log (0x2C, bit 8), calibration autosave (bit 9),
         * tuning schema v2 record (0x2D/0x2E, bit 10), macros
         * (0x2F/0x30, bit 11), audio-to-rumble option (bit 12). */
        r[0] = 1u;
        r[1] = 0xFFu;
        r[2] = 0x1Fu;
        unsigned len = sizeof(STADIA_BUILD_ID) - 1u;
        if (len > 56u)
            len = 56u;
        for (unsigned i = 0; i < len; i++)
            r[3 + i] = (uint8_t)id[i];
        hid_cfg_reply(op, r, (uint8_t)(3u + len), 0u);
        break;
    }
    case 0x21u:
        if (n != 0u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        g_a20_tuning[0] = g_led_level;
        hid_cfg_reply(op, g_a20_tuning, A20_BASE_SIZE, 0u);
        break;
    case 0x22u:
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
            hid_cfg_reply(op, 0, 0u, 7u);
            break;
        }
        g_a20_tuning[0] = g_led_level;
        if (n != 2u || !a20_set(c[3], c[4])) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        g_led_level = g_a20_tuning[0];
        if (c[3] == 0u)
            g_req_led_level = g_led_level;
        a20_profile_store_live(a20_tuning_profile(g_controller_profile, g_xbox_ble));
        if (c[3] == 0u)
            for (unsigned p = 0; p < PROFILE_COUNT; p++)
                g_a20_profile_tuning[p][0] = g_led_level;
        hid_cfg_reply(op, g_a20_tuning, A20_BASE_SIZE, 0u);
        break;
    case 0x23u:
        if (n != 0u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        r[0] = g_a20_battery_flags;
        r[1] = (uint8_t)g_bat_soc;
        r[2] = (uint8_t)g_bat_mv;
        r[3] = (uint8_t)(g_bat_mv >> 8);
        r[4] = (uint8_t)g_bat_ma;
        r[5] = (uint8_t)((uint16_t)g_bat_ma >> 8);
        r[6] = g_stick_calibrating ? 1u : (g_stick_center_calibrated ? 2u : 0u);
        r[7] = g_range_capture.active ? 1u : (g_stick_range.valid ? 2u : 0u);
        for (unsigned i = 0; i < 4; i++) {
            unsigned axis = (i + 2u) % 4u;
            r[8 + i * 2] = (uint8_t)g_stick_center_cal[axis];
            r[9 + i * 2] = (uint8_t)(g_stick_center_cal[axis] >> 8);
        }
        hid_cfg_reply(op, r, 16u, 0u);
        break;
    case 0x24u:
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
            hid_cfg_reply(op, 0, 0u, 7u);
            break;
        }
        if (n == 1u) {
            /* Calibration: 0 center (alias of the empty payload, sent by
             * older web builds), 1 range start, 2 range finish, 3 range
             * cancel, 4 forget range, 5 reset center and range to factory. */
            if (c[3] == 0u) {
                g_range_capture.active = 0u;
                g_cal_autosave = 1u;
                if (!g_stick_calibrating)
                    g_a20_cal_request = 1u;
                g_a20_led_refresh = 1u;
            } else if (c[3] == 1u && !g_stick_calibrating) {
                a20_range_capture_start(&g_range_capture);
                g_a20_led_refresh = 1u;
            } else if (c[3] == 2u && g_range_capture.active) {
                int ok = a20_range_capture_finish(&g_range_capture, &g_stick_range);
                g_a20_led_refresh = 1u;
                if (!ok) {
                    hid_cfg_reply(op, 0, 0u, 4u);
                    break;
                }
                if (nvm_save_calibration() != 0) {
                    hid_cfg_reply(op, 0, 0u, 5u);
                    break;
                }
            } else if (c[3] == 3u) {
                g_range_capture.active = 0u;
                g_a20_led_refresh = 1u;
            } else if (c[3] == 4u) {
                g_stick_range.valid = 0u;
                if (nvm_save_calibration() != 0) {
                    hid_cfg_reply(op, 0, 0u, 5u);
                    break;
                }
            } else if (c[3] == 5u) {
                g_stick_calibrating = 0u;
                g_a20_cal_request = 0u;
                g_cal_autosave = 0u;
                g_stick_center_calibrated = 0u;
                g_range_capture.active = 0u;
                g_stick_range.valid = 0u;
                g_a20_reset_centers = 1u;
                g_a20_led_refresh = 1u;
                if (nvm_save_calibration() != 0) {
                    hid_cfg_reply(op, 0, 0u, 5u);
                    break;
                }
            } else {
                hid_cfg_reply(op, 0, 0u, 4u);
                break;
            }
            r[0] = g_range_capture.active ? 1u : (g_stick_range.valid ? 2u : 0u);
            hid_cfg_reply(op, r, 1u, 0u);
            break;
        }
        if (n != 0u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        /* Idempotent: a repeated center request while sampling (or with a
         * range capture open) is not an error. The old BAD_ARG here made
         * the center button look dead right after a reset. */
        g_range_capture.active = 0u;
        g_cal_autosave = 1u;
        if (!g_stick_calibrating)
            g_a20_cal_request = 1u;
        hid_cfg_reply(op, 0, 0u, 0u);
        break;
    case 0x25u:
        if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
            hid_cfg_reply(op, 0, 0u, 7u);
            break;
        }
        if (n != 1u || c[3] > 1u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        bt_set_rumble(c[3] == 0u ? 100u : 0u, c[3] == 1u ? 100u : 0u);
        if (g_rumble_wdog)
            g_rumble_wdog = 3000u;
        hid_cfg_reply(op, 0, 0u, 0u);
        break;
    case 0x26u: /* GET_PROFILE_TUNING: UI index, then index + record. */
        if (n != 1u || c[3] >= 5u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        r[0] = c[3];
        for (unsigned i = 0; i < A20_BASE_SIZE; i++)
            r[1u + i] = g_a20_profile_tuning[c[3]][i];
        hid_cfg_reply(op, r, (uint8_t)(A20_BASE_SIZE + 1u), 0u);
        break;
    case 0x27u: /* SET_PROFILE_TUNING: UI index, key, value. */
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
            hid_cfg_reply(op, 0, 0u, 7u);
            break;
        }
        if (n != 3u || c[3] >= 5u || c[4] >= A20_TUNING_SIZE) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        {
            uint8_t old = g_a20_profile_tuning[c[3]][c[4]];
            g_a20_profile_tuning[c[3]][c[4]] = c[5];
            if (!a20_valid(g_a20_profile_tuning[c[3]])) {
                g_a20_profile_tuning[c[3]][c[4]] = old;
                hid_cfg_reply(op, 0, 0u, 4u);
                break;
            }
            if (c[4] == 0u) {
                g_led_level = c[5];
                g_req_led_level = g_led_level;
                for (unsigned p = 0; p < PROFILE_COUNT; p++)
                    g_a20_profile_tuning[p][0] = g_led_level;
            }
            if (c[3] == a20_tuning_profile(g_controller_profile, g_xbox_ble)) {
                a20_profile_select(c[3]);
                g_a20_tuning[0] = g_led_level;
                g_a20_profile_tuning[c[3]][0] = g_led_level;
            }
            r[0] = c[3];
            for (unsigned i = 0; i < A20_BASE_SIZE; i++)
                r[1u + i] = g_a20_profile_tuning[c[3]][i];
            hid_cfg_reply(op, r, (uint8_t)(A20_BASE_SIZE + 1u), 0u);
            break;
        }
    case 0x28u: /* GET_PROFILE_RECORD: UI index -> index, size, record. The size stays
     * the 36-key v1 record; schema v2 lives behind 0x2D/0x2E. */
        if (n != 1u || c[3] >= 5u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        if (c[3] == a20_tuning_profile(g_controller_profile, g_xbox_ble)) {
            g_a20_tuning[0] = g_led_level;
            a20_profile_store_live(c[3]);
        }
        r[0] = c[3];
        r[1] = A20_V1_SIZE;
        for (unsigned i = 0; i < A20_V1_SIZE; i++)
            r[2u + i] = g_a20_profile_tuning[c[3]][i];
        hid_cfg_reply(op, r, (uint8_t)(A20_V1_SIZE + 2u), 0u);
        break;
    case 0x29u: { /* SET_PROFILE_RECORD: UI index, first key, count, values.
                   * Applied only if the whole resulting record is valid, so a
                   * preset or an import never leaves a half-written profile. */
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
            hid_cfg_reply(op, 0, 0u, 7u);
            break;
        }
        uint8_t ui = c[3], first = c[4], count = c[5];
        if (n < 3u || ui >= 5u || count == 0u || (unsigned)count + 3u != n ||
            (unsigned)first + count > A20_V1_SIZE) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        uint8_t rec[A20_TUNING_SIZE];
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            rec[i] = g_a20_profile_tuning[ui][i];
        for (unsigned i = 0; i < count; i++)
            rec[first + i] = c[6u + i];
        if (!a20_valid(rec)) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            g_a20_profile_tuning[ui][i] = rec[i];
        if (first == 0u) {
            g_led_level = rec[0];
            g_req_led_level = g_led_level;
            for (unsigned p = 0; p < PROFILE_COUNT; p++)
                g_a20_profile_tuning[p][0] = g_led_level;
        }
        if (ui == a20_tuning_profile(g_controller_profile, g_xbox_ble)) {
            a20_profile_select(ui);
            g_a20_tuning[0] = g_led_level;
        }
        r[0] = ui;
        r[1] = A20_V1_SIZE;
        for (unsigned i = 0; i < A20_V1_SIZE; i++)
            r[2u + i] = g_a20_profile_tuning[ui][i];
        hid_cfg_reply(op, r, (uint8_t)(A20_V1_SIZE + 2u), 0u);
        break;
    }
    case 0x2Au: /* GET_OPTIONS: options, options the image supports. */
        if (n != 0u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        r[0] = g_options;
        r[1] = (uint8_t)(STADIA_OPT_BATTERY_ALERT | STADIA_OPT_TOURNAMENT_LOCK |
                         STADIA_OPT_AUDIO_RUMBLE |
                         (STADIA_PRODUCTION_NO_CDC ? STADIA_OPT_DEBUG : 0u));
        r[2] = usb_no_cdc() ? 0u : 1u; /* CDC console enumerated right now */
        hid_cfg_reply(op, r, 3u, 0u);
        break;
    case 0x2Bu: { /* SET_OPTIONS: mask, value. Saved at once; a debug-mode
                   * change re-enumerates USB after the reply is read. While
                   * the tournament lock is on, options are read-only here:
                   * the lock chord is the only way out. */
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
            hid_cfg_reply(op, 0, 0u, 7u);
            break;
        }
        if (n != 2u || (c[3] & ~STADIA_OPTIONS_MASK)) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        uint8_t before = g_options;
        g_options = (uint8_t)((g_options & ~c[3]) | (c[4] & c[3]));
        if (!STADIA_PRODUCTION_NO_CDC)
            g_options &= (uint8_t)~STADIA_OPT_DEBUG;
        int rc = nvm_save_options();
        if ((before ^ g_options) & STADIA_OPT_DEBUG) {
            g_usb_restart_req = 1u;
            g_usb_restart_wait = 400u;
        }
        r[0] = g_options;
        hid_cfg_reply(op, r, 1u, rc == 0 ? 0u : 5u);
        break;
    }
    case 0x2Cu: { /* HOST_LOG: start index from the oldest record, or
                   * 0xFF to clear. Reply page format: host_log.h. */
        if (n != 1u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        uint8_t start = c[3];
        if (start == 0xFFu) {
            if (tournament_locked()) {
                hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
                break;
            }
            /* Clearing is a write, so it takes the paired-BLE gate the
             * other writes have; reading the log does not. */
            if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
                hid_cfg_reply(op, 0, 0u, 7u);
                break;
            }
            host_log_clear();
            start = 0u;
        }
        unsigned len = host_log_page(start, wired_out_count, wired_bad, r);
        hid_cfg_reply(op, r, (uint8_t)len, 0u);
        break;
    }
    case 0x2Du: /* GET_PROFILE_RECORD_V2: as 0x28, whole schema v2 record. */
        if (n != 1u || c[3] >= 5u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        if (c[3] == a20_tuning_profile(g_controller_profile, g_xbox_ble)) {
            g_a20_tuning[0] = g_led_level;
            a20_profile_store_live(c[3]);
        }
        r[0] = c[3];
        r[1] = A20_TUNING_SIZE;
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            r[2u + i] = g_a20_profile_tuning[c[3]][i];
        hid_cfg_reply(op, r, (uint8_t)(A20_TUNING_SIZE + 2u), 0u);
        break;
    case 0x2Eu: { /* SET_PROFILE_RECORD_V2: as 0x29, keys up to schema v2. */
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
            hid_cfg_reply(op, 0, 0u, 7u);
            break;
        }
        uint8_t ui = c[3], first = c[4], count = c[5];
        if (n < 3u || ui >= 5u || count == 0u || (unsigned)count + 3u != n ||
            (unsigned)first + count > A20_TUNING_SIZE) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        uint8_t rec[A20_TUNING_SIZE];
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            rec[i] = g_a20_profile_tuning[ui][i];
        for (unsigned i = 0; i < count; i++)
            rec[first + i] = c[6u + i];
        if (!a20_valid(rec)) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            g_a20_profile_tuning[ui][i] = rec[i];
        if (first == 0u) {
            g_led_level = rec[0];
            g_req_led_level = g_led_level;
            for (unsigned p = 0; p < PROFILE_COUNT; p++)
                g_a20_profile_tuning[p][0] = g_led_level;
        }
        if (ui == a20_tuning_profile(g_controller_profile, g_xbox_ble)) {
            a20_profile_select(ui);
            g_a20_tuning[0] = g_led_level;
        }
        r[0] = ui;
        r[1] = A20_TUNING_SIZE;
        for (unsigned i = 0; i < A20_TUNING_SIZE; i++)
            r[2u + i] = g_a20_profile_tuning[ui][i];
        hid_cfg_reply(op, r, (uint8_t)(A20_TUNING_SIZE + 2u), 0u);
        break;
    }
    case 0x2Fu: { /* GET_MACRO: slot, offset -> slot, offset, total, bytes.
                   * The slot image is the NVM record (macro.h), CRC and
                   * all, so the editor sees exactly what is stored. */
        if (n != 3u || c[3] >= MACRO_SLOTS) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        unsigned offset = (unsigned)c[4] | ((unsigned)c[5] << 8);
        if (offset > MACRO_SLOT_BYTES) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        unsigned chunk = MACRO_SLOT_BYTES - offset;
        if (chunk > 54u)
            chunk = 54u;
        r[0] = c[3];
        r[1] = (uint8_t)offset;
        r[2] = (uint8_t)(offset >> 8);
        r[3] = (uint8_t)MACRO_SLOT_BYTES;
        r[4] = (uint8_t)(MACRO_SLOT_BYTES >> 8);
        const uint8_t *src = (const uint8_t *)&g_macro_slots[c[3]];
        for (unsigned i = 0; i < chunk; i++)
            r[5u + i] = src[offset + i];
        hid_cfg_reply(op, r, (uint8_t)(5u + chunk), 0u);
        break;
    }
    case 0x30u: { /* SET_MACRO: slot, offset, flags, bytes. Chunks stage in
                   * RAM in order from offset 0; the chunk with flag bit 0
                   * commits: validate, swap the slot in and save once, so
                   * the flash write window is a single NVM save and a
                   * dropped transfer changes nothing. */
        static uint8_t stage[MACRO_SLOT_BYTES];
        static uint8_t stage_slot = 0xFFu;
        static unsigned stage_len;
        if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
            hid_cfg_reply(op, 0, 0u, 7u);
            break;
        }
        if (macro_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        if (n < 4u || c[3] >= MACRO_SLOTS || (c[6] & ~1u)) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        unsigned offset = (unsigned)c[4] | ((unsigned)c[5] << 8);
        unsigned chunk = (unsigned)n - 4u;
        if (offset == 0u) {
            stage_slot = c[3];
            stage_len = 0u;
        }
        if (c[3] != stage_slot || offset != stage_len ||
            offset + chunk > MACRO_SLOT_BYTES) {
            stage_slot = 0xFFu;
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        for (unsigned i = 0; i < chunk; i++)
            stage[offset + i] = c[7u + i];
        stage_len += chunk;
        if (!(c[6] & 1u)) {
            r[0] = c[3];
            r[1] = (uint8_t)stage_len;
            r[2] = (uint8_t)(stage_len >> 8);
            hid_cfg_reply(op, r, 3u, 0u);
            break;
        }
        stage_slot = 0xFFu;
        macro_slot_t slot;
        for (unsigned i = 0; i < MACRO_SLOT_BYTES; i++)
            ((uint8_t *)&slot)[i] = stage[i];
        if (stage_len != MACRO_SLOT_BYTES || !macro_slot_valid(&slot)) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        macro_slot_t previous = g_macro_slots[c[3]];
        g_macro_slots[c[3]] = slot;
        if (g_macro_state.active == (int8_t)c[3])
            g_macro_state.active = -1;
        int rc = nvm_save();
        if (rc != 0)
            g_macro_slots[c[3]] = previous;
        r[0] = c[3];
        r[1] = slot.step_count;
        hid_cfg_reply(op, r, 2u, rc == 0 ? 0u : 5u);
        break;
    }
#endif
    case 0x01u: /* GET_INFO */
        r[0] = 1u;
        r[1] = 2u;
        r[2] = 0u;
        r[3] = g_controller_profile;
        r[4] = (uint8_t)PROFILE_COUNT;
        r[5] = (uint8_t)((g_nvm_loaded ? 1u : 0u) | (wired_xbox() ? 2u : 0u) |
                         (STADIA_A20 ? 0x10u : 0u));
        hid_cfg_reply(op, r, 18u, 0u);
        break;
    case 0x02u: /* GET_SETTINGS */
        r[0] = g_controller_profile;
        r[1] = (uint8_t)(g_xbox_ble ? 1u : 0u);
        r[9] = (uint8_t)(int8_t)g_nvm_load_rc;
        hid_cfg_reply(op, r, 10u, 0u);
        break;
    case 0x03u: /* SET_PROFILE */
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        if (n < 1u || c[3] >= (uint8_t)PROFILE_COUNT) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        g_hid_profile_req = (int8_t)profile_config_target(c[3]);
        g_hid_profile_wait = 200u;
        hid_cfg_reply(op, 0, 0u, 0u);
        break;
    case 0x04u: /* SET_OPTION: key 0x01 = profile, rest not supported */
        if (n < 2u) {
            hid_cfg_reply(op, 0, 0u, 4u);
            break;
        }
        if (c[3] == 0x01u && tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
        } else if (c[3] == 0x01u && c[4] < (uint8_t)PROFILE_COUNT) {
            g_hid_profile_req = (int8_t)profile_config_target(c[4]);
            g_hid_profile_wait = 200u;
            hid_cfg_reply(op, 0, 0u, 0u);
        } else {
            hid_cfg_reply(op, 0, 0u, 6u);
        }
        break;
    case 0x05u: { /* SAVE */
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
#if STADIA_A20
        int rc;
        if (g_hid_cfg_from_ble && !a20_cfg_ble_paired()) {
            if (a20_has_pending_changes()) {
                hid_cfg_reply(op, 0, 0u, 7u);
                break;
            }
            rc = nvm_save(); /* Legacy profile/bond save, no A20 promotion. */
        } else
            rc = nvm_save_a20_user();
#else
        int rc = nvm_save();
#endif
        hid_cfg_reply(op, 0, 0u, rc == 0 ? 0u : 5u);
        break;
    }
    case 0x06u: { /* RESET_DEFAULTS */
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        int rc = nvm_erase_sector();
        if (rc == 0) {
            uint8_t before = g_options;
            g_options = STADIA_OPT_BATTERY_ALERT;
            if ((before ^ g_options) & STADIA_OPT_DEBUG) {
                g_usb_restart_req = 1u;
                g_usb_restart_wait = 400u;
            }
        }
#if STADIA_A20
        if (rc == 0) {
            a20_reset();
            a20_reset_profiles();
            g_led_level = g_a20_tuning[0];
            g_req_led_level = g_led_level;
            a20_profile_select(a20_tuning_profile(g_controller_profile, g_xbox_ble));
            g_stick_center_calibrated = 0u;
            g_stick_calibrating = 0u;
            g_a20_cal_request = 0u;
            g_range_capture.active = 0u;
            g_stick_range.valid = 0u;
            g_stick_range_committed.valid = 0u;
            g_a20_reset_centers = 1u;
            a20_snapshot_live(&g_a20_committed, g_stick_center_cal, 0u);
            /* Reset drops v2 tuning (defaults above) and macros (slots
             * cleared below); the next capture rewrites both records. */
            for (unsigned i = 0; i < MACRO_SLOTS; i++)
                macro_slot_clear(&g_macro_slots[i]);
            macro_state_init(&g_macro_state);
            g_macro_led = 0u;
        }
#endif
        g_hid_profile_req = PROFILE_STADIA;
        hid_cfg_reply(op, 0, 0u, rc == 0 ? 0u : 5u);
        break;
    }
    case 0x0Au: /* ENTER_SDP: reboot into ROM serial download (update mode) */
        if (tournament_locked()) {
            hid_cfg_reply(op, 0, 0u, HID_CFG_STATUS_LOCKED);
            break;
        }
        g_hid_sdp_req = 1u;
        g_hid_sdp_wait = 400u;
        hid_cfg_reply(op, 0, 0u, 0u);
        break;
    case 0x70u: { /* bond/NVM diagnostics for the desktop CLI. Bytes
                   * 23..42 append the BT UART counters as u32 LE:
                   * overruns, ring drops, TX timeouts, ACL oversize,
                   * RX resyncs; 43..54 reconnect timeouts, ACL stall
                   * resets, watchdog fault count | enabled << 8. */
        uint32_t kc = 0u, bc = 0u;
        for (uint32_t i = 0u; i < 4u; ++i)
            if (g_link_keys[i].valid)
                kc++;
        for (uint32_t i = 0u; i < 4u; ++i)
            if (g_ble_bonds[i].valid)
                bc++;
        r[0] = (uint8_t)(int8_t)g_nvm_last_save_rc;
        r[1] = (uint8_t)(int8_t)g_nvm_load_rc;
        r[2] = (uint8_t)kc;
        r[3] = (uint8_t)bc;
        r[4] = g_ble_bond_dirty;
        r[5] = g_bt_link_dirty;
        r[6] = (uint8_t)g_nvm_saved_sig;
        r[7] = (uint8_t)(g_nvm_saved_sig >> 8);
        r[8] = (uint8_t)(g_nvm_saved_sig >> 16);
        r[9] = (uint8_t)(g_nvm_saved_sig >> 24);
        r[10] = g_nvm.profile;
        r[11] = g_nvm.xbox_ble;
        r[12] = g_nvm.ble[0].valid;
        r[13] = g_nvm.ble[1].valid;
        for (uint32_t i = 0u; i < 6u; ++i)
            r[14 + i] = g_factory_bt_addr[i];
        r[20] = g_bt_base_saved;
        r[21] = g_bt_link_dirty;
        r[22] = g_ble_bond_dirty;
        {
            const uint32_t counters[8] = {g_bt_uart_overruns, g_bt_ring_drops,
                                          g_bt_uart_tx_timeouts, g_bt_acl_oversize,
                                          g_bt_rx_resyncs, g_bt_reconn_timeouts,
                                          g_bt_acl_stall_resets,
                                          (uint32_t)g_wdog_faults |
                                              ((uint32_t)g_wdog_enabled << 8)};
            for (uint32_t i = 0u; i < 8u; ++i)
                for (uint32_t j = 0u; j < 4u; ++j)
                    r[23u + i * 4u + j] = (uint8_t)(counters[i] >> (8u * j));
        }
        hid_cfg_reply(op, r, 55u, 0u);
        break;
    }
    default:
        hid_cfg_reply(op, 0, 0u, 3u);
        break;
    }
}

/* ---- Persistence self-test (console T / N / Y) ---------------------- */
static void nvm_diag_status_reg(void) {
    uint32_t sr = 0u;
    int rc = nvm_read_status(&sr);
    usb_cdc_puts("Q sr rc=");
    usb_cdc_put_i32(rc);
    usb_cdc_puts(" sr=0x");
    usb_cdc_put_hex8((uint8_t)sr);
    usb_cdc_puts("\r\n");
    nvm_diag_flush();
}

static void nvm_diag_lut(void) {
    usb_cdc_puts("L:");
    for (uint32_t i = 0u; i < 64u; ++i) {
        if ((i & 3u) == 0u) {
            usb_cdc_puts("\r\n");
            usb_cdc_put_u32(i / 4u);
            usb_cdc_puts(":");
        }
        usb_cdc_puts(" ");
        usb_cdc_put_hex32(REG32(FSPI_BASE + 0x200u + i * 4u));
    }
    usb_cdc_puts("\r\n");
    nvm_diag_flush();
}

static void nvm_diag_test_bump(void) {
    const nvm_blob_t *r = (const nvm_blob_t *)NVM_SECTOR_ADDR;
    uint8_t cur = 0u;
    if (r->magic == NVM_MAGIC && r->version == NVM_VERSION &&
        r->profile_count == (uint32_t)PROFILE_COUNT) {
        cur = r->pad[0];
    }
    nvm_capture();
    g_nvm.pad[0] = (uint8_t)(cur + 1u);
    g_nvm.crc = nvm_crc32(&g_nvm, (uint32_t)offsetof(nvm_blob_t, crc));
    int rc = nvm_write_blob(&g_nvm, (uint32_t)sizeof(g_nvm));
    nvm_dcache_invalidate(NVM_SECTOR_ADDR, 64u);
    usb_cdc_puts("T write rc=");
    usb_cdc_put_i32(rc);
    usb_cdc_puts(" counter=");
    usb_cdc_put_u32((uint32_t)g_nvm.pad[0]);
    usb_cdc_puts(" crc=0x");
    usb_cdc_put_hex32(g_nvm.crc);
    usb_cdc_puts(" @0x");
    usb_cdc_put_hex32(NVM_SECTOR_ADDR);
    usb_cdc_puts("\r\n");
    nvm_diag_flush();
}

static void nvm_diag_status(void) {
    const nvm_blob_t *r = (const nvm_blob_t *)NVM_SECTOR_ADDR;
    nvm_dcache_invalidate(NVM_SECTOR_ADDR, 64u);
    usb_cdc_puts("N load_rc=");
    usb_cdc_put_i32(g_nvm_load_rc);
    usb_cdc_puts(" save_rc=");
    usb_cdc_put_i32(g_nvm_last_save_rc);
    usb_cdc_puts(" magic=0x");
    usb_cdc_put_hex32(r->magic);
    usb_cdc_puts(" version=0x");
    usb_cdc_put_hex32(r->version);
    usb_cdc_puts(" profile=");
    usb_cdc_put_u32((uint32_t)r->profile);
    usb_cdc_puts(" pd0=");
    usb_cdc_put_u32((uint32_t)r->pad[0]);
    usb_cdc_puts(" crc=0x");
    usb_cdc_put_hex32(r->crc);
    usb_cdc_puts(" calc=0x");
    usb_cdc_put_hex32(nvm_crc32(r, (uint32_t)offsetof(nvm_blob_t, crc)));
    usb_cdc_puts("\r\n");
    nvm_diag_flush();
}

static void nvm_diag_reboot(void) {
    usb_cdc_puts("Y reboot\r\n");
    nvm_diag_flush();
    for (volatile uint32_t d = 0u; d < 300000u; ++d) {
    }
    REG32(0xE000ED0Cu) = (0x5FAu << 16) | (1u << 2); /* AIRCR SYSRESETREQ */
    for (;;) {
    }
}

/* ---- Persistence probes (read-only; safe to run any time) ------------ *
 * Nothing here erases or programs.  It only reads the state the stock
 * firmware's save path depends on, so a hardware session can decide which
 * route (BEE / BootROM API / raw FlexSPI) is viable.  See nvm_flash.h and
 * docs/persistence-re.md. */
static void nvm_diag_dump_window(const char *tag, uint32_t addr) {
    uint8_t w[64];
    nvm_cpu_peek(addr, w, sizeof(w));
    usb_cdc_puts(tag);
    usb_cdc_puts(" @0x");
    usb_cdc_put_hex32(addr);
    usb_cdc_puts(" kvs=");
    usb_cdc_put_u32((uint32_t)nvm_looks_kvs(w));
    usb_cdc_puts(" ff16=");
    usb_cdc_put_u32(nvm_ff_blocks(w, sizeof(w)));
    usb_cdc_puts(" w=");
    for (uint32_t i = 0u; i < 16u; ++i)
        usb_cdc_put_hex8(w[i]);
    usb_cdc_puts("\r\n");
}

static void nvm_diag_readonly(void) {
    /* BEE state as the hardware currently reports it. */
    usb_cdc_puts("BEE ctrl=0x");
    usb_cdc_put_hex32(BEE_CTRL);
    usb_cdc_puts(" status=0x");
    usb_cdc_put_hex32(BEE_STATUS);
    usb_cdc_puts(" ccgr4=0x");
    usb_cdc_put_hex32(CCM_CCGR4);
    usb_cdc_puts("\r\n");

    /* BootROM flash API pointer, exactly what the stock driver exposes. */
    nvm_rom_info_t ri;
    nvm_probe_rom(&ri);
    usb_cdc_puts("ROM ptr=0x");
    usb_cdc_put_hex32(ri.ptr);
    usb_cdc_puts(" slot=0x");
    usb_cdc_put_hex32(ri.slot);
    usb_cdc_puts(" ver=0x");
    usb_cdc_put_hex32(ri.version);
    usb_cdc_puts(" ok=");
    usb_cdc_put_u32((uint32_t)ri.ok);
    usb_cdc_puts(" drv=");
    for (uint32_t i = 0u; i < 6u; ++i) {
        usb_cdc_put_hex32(ri.drv[i]);
        usb_cdc_puts(" ");
    }
    usb_cdc_puts("\r\n");

    /* OCOTP BEE key select / config words (read-only shadow). */
    usb_cdc_puts("OCOTP 410=0x");
    usb_cdc_put_hex32(REG32(OCOTP_BASE + 0x410u));
    usb_cdc_puts(" 420=0x");
    usb_cdc_put_hex32(REG32(OCOTP_BASE + 0x420u));
    usb_cdc_puts(" 460=0x");
    usb_cdc_put_hex32(REG32(OCOTP_BASE + 0x460u));
    usb_cdc_puts("\r\n");

    /* The four stores the stock firmware would save into.  If BEE is
     * already on (boot loader leaves it for us) they read as plaintext
     * KVS; otherwise this is raw ciphertext.  Drop the cache first so we
     * never report stale lines. */
    nvm_dcache_invalidate(0x60006000u, 0x3A000u);
    nvm_diag_dump_window("KVS user   ", KVS_USER_ADDR);
    nvm_diag_dump_window("KVS bt     ", KVS_BT_ADDR);
    nvm_diag_dump_window("KVS factory", KVS_FACTORY_ADDR);
    nvm_diag_dump_window("KVS boot   ", KVS_BOOT_ADDR);

    /* Slot-A tail we tried to write; shows whether raw FlexSPI ever stuck. */
    nvm_diag_dump_window("NVM tail   ", NVM_SECTOR_ADDR);

    /* The FCB at 0x60000000 defines whatever LUT the boot loader installed.
     * If sequences 5 (erase) / 9 (program) are all-zero there is no native
     * erase/program LUT, which is exactly why raw IPCMD writes did nothing. */
    {
        const volatile uint32_t *fcb = (const volatile uint32_t *)0x60000000u;
        usb_cdc_puts("FCB tag=0x");
        usb_cdc_put_hex32(fcb[0]);
        usb_cdc_puts(" ver=0x");
        usb_cdc_put_hex32(fcb[1]);
        usb_cdc_puts("\r\nLUT(runtime):");
        for (uint32_t i = 0u; i < 18u; ++i) {
            usb_cdc_puts(" ");
            usb_cdc_put_hex32(REG32(FSPI_BASE + 0x200u + i * 8u));
            usb_cdc_put_hex32(REG32(FSPI_BASE + 0x204u + i * 8u));
        }
        usb_cdc_puts("\r\n");
    }
}

/* Extended write experiment on the slot-A tail.  Console-only ('W'); never
 * called at boot.  Prints the status register after each step so we can tell
 * hardware write-protect (BP bits / WP#) from a missing LUT sequence or a
 * busy flash.  Touches only 0x607FF000, a sector we own. */
static void nvm_diag_write_test(void) {
    const uint32_t addr = NVM_SECTOR_ADDR;
    uint32_t sr = 0u;
    int rs;

    int we = nvm_find_seq(0x06u);
    int ws = nvm_find_seq(0x01u);
    int er = nvm_find_erase_seq();
    int pg = nvm_find_program_seq();

    /* If the boot LUT left erase/program empty, install our own sequences
     * into seq 5 / 9 before retrying.  This is the one code path that can
     * turn "IP command completes but nothing changes" into a real write. */
    if (er < 0 || pg < 0) {
        nvm_install_lut();
        er = nvm_find_erase_seq();
        pg = nvm_find_program_seq();
        usb_cdc_puts("W installed LUT\r\n");
    }

    usb_cdc_puts("W seq we=");
    usb_cdc_put_u32((uint32_t)we);
    usb_cdc_puts(" ws=");
    usb_cdc_put_u32((uint32_t)ws);
    usb_cdc_puts(" er=");
    usb_cdc_put_u32((uint32_t)er);
    usb_cdc_puts(" pg=");
    usb_cdc_put_u32((uint32_t)pg);
    usb_cdc_puts("\r\n");
    nvm_diag_flush();

    rs = nvm_read_status(&sr);
    usb_cdc_puts("W sr0 rc=");
    usb_cdc_put_u32((uint32_t)rs);
    usb_cdc_puts(" sr=0x");
    usb_cdc_put_hex8((uint8_t)sr);
    usb_cdc_puts("\r\n");
    nvm_diag_flush();

    if (we >= 0 && ws >= 0) {
        uint8_t b = 0x00u; /* SR1: clear BP, SRP */
        (void)nvm_run_seq((uint32_t)we, 0u, 0u, 0);
        (void)nvm_run_seq((uint32_t)ws, 0u, 1u, &b);
        rs = nvm_read_status(&sr);
        usb_cdc_puts("W wrsr rc=");
        usb_cdc_put_u32((uint32_t)rs);
        usb_cdc_puts(" sr=0x");
        usb_cdc_put_hex8((uint8_t)sr);
        usb_cdc_puts("\r\n");
        nvm_diag_flush();
    }

    if (we >= 0 && er >= 0) {
        (void)nvm_run_seq((uint32_t)we, 0u, 0u, 0);
        int rc = nvm_run_seq((uint32_t)er, addr, 0u, 0);
        rs = nvm_read_status(&sr);
        usb_cdc_puts("W erase rc=");
        usb_cdc_put_u32((uint32_t)rc);
        usb_cdc_puts(" sr=0x");
        usb_cdc_put_hex8((uint8_t)sr);
        usb_cdc_puts("\r\n");
        nvm_diag_flush();
    }

    {
        uint8_t rb[8];
        int ipr = nvm_ip_read(addr, rb, sizeof(rb));
        usb_cdc_puts("W erase_verify rc=");
        usb_cdc_put_u32((uint32_t)ipr);
        usb_cdc_puts(" =");
        for (uint32_t i = 0u; i < sizeof(rb); ++i)
            usb_cdc_put_hex8(rb[i]);
        usb_cdc_puts("\r\n");
        nvm_diag_flush();
    }

    if (we >= 0 && pg >= 0) {
        uint8_t pat[8] = {0x53u, 0x54u, 0x44u, 0x32u, 0x11u, 0x22u, 0x33u, 0x44u};
        (void)nvm_run_seq((uint32_t)we, 0u, 0u, 0);
        int rc = nvm_run_seq((uint32_t)pg, addr, sizeof(pat), pat);
        rs = nvm_read_status(&sr);
        usb_cdc_puts("W prog rc=");
        usb_cdc_put_u32((uint32_t)rc);
        usb_cdc_puts(" sr=0x");
        usb_cdc_put_hex8((uint8_t)sr);
        usb_cdc_puts("\r\n");
        nvm_diag_flush();

        uint8_t rb[8];
        int ipr = nvm_ip_read(addr, rb, sizeof(rb));
        usb_cdc_puts("W prog_verify rc=");
        usb_cdc_put_u32((uint32_t)ipr);
        usb_cdc_puts(" =");
        for (uint32_t i = 0u; i < sizeof(rb); ++i)
            usb_cdc_put_hex8(rb[i]);
        usb_cdc_puts("\r\n");
        nvm_diag_flush();
    }
}

/* BEE Region-1 enable probe (route A).  Console-only ('E'); never at boot.
 *
 * Stock sequence (bruce 0x6005f07c -> 0x60052364/0x60052378):
 *   CCM_CCGR4 |= 0xC0;
 *   BEE_CTRL = 6;                    <- BEE_Init(); clears SECURITY_LEVEL+keys
 *   REGION1_BOT = 0x60006000; REGION1_TOP = 0x60040000;
 *   BEE_CTRL = 6 | (mode << 14) | 0x11;
 *   invalidate D-cache over the window.
 *
 * Two rounds of hardware probing showed that this alone is not sufficient on
 * this unit: the window reads back as raw ciphertext even with CTRL=0x4417.
 * On RT10xx the AHB read path is additionally gated per FAC region by
 * IOMUXC_GPR11[BEE_DE_RX_EN] (bits 8..11) with the window in GPR18/19..24/25
 * (see NXP AN12604 / mcuboot encrypted-xip).  The stock app never touches
 * IOMUXC, so this probe dumps those registers and, if needed, attaches the KVS
 * window to a free FAC slot before re-programming BEE.
 *
 * Read-only with respect to NOR. */
static void bee_program(uint32_t mode, uint32_t off) {
    if (BEE_CTRL & 1u)
        BEE_CTRL &= ~1u; /* disable before reconfig */
    for (uint32_t t = 0u; t < 1000000u; ++t) {
        if (BEE_STATUS & 0x100u)
            break; /* BEE_IDLE */
    }
    BEE_CTRL = 6u; /* BEE_Init */
    for (uint32_t t = 0u; t < 1000000u; ++t) {
        if (BEE_STATUS & 0x100u)
            break;
    }
    BEE_REGION1_BOT = 0x60006000u;
    BEE_REGION1_TOP = 0x60040000u;
    BEE_ADDR_OFFSET1 = off & 0xFFFFu;
    BEE_CTRL = 6u | (mode << 14) | 0x11u;
}

static void bee_program_nonce(uint32_t mode, uint32_t off, const uint32_t n[3]) {
    if (BEE_CTRL & 1u)
        BEE_CTRL &= ~1u;
    for (uint32_t t = 0u; t < 1000000u; ++t) {
        if (BEE_STATUS & 0x100u)
            break;
    }
    BEE_CTRL = 6u;
    for (uint32_t t = 0u; t < 1000000u; ++t) {
        if (BEE_STATUS & 0x100u)
            break;
    }
    BEE_REGION1_BOT = 0x60006000u;
    BEE_REGION1_TOP = 0x60040000u;
    BEE_ADDR_OFFSET1 = off & 0xFFFFu;
    REG32(BEE_BASE + 0x30u) = n[0]; /* CTR_NONCE1_W0 */
    REG32(BEE_BASE + 0x34u) = n[1]; /* CTR_NONCE1_W1 */
    REG32(BEE_BASE + 0x38u) = n[2]; /* CTR_NONCE1_W2 */
    REG32(BEE_BASE + 0x3Cu) = 0u;   /* CTR_NONCE1_W3 */
    BEE_CTRL = 6u | (mode << 14) | 0x11u;
}

static void bee_report(const char *tag, uint8_t *w, uint8_t *ip) {
    int rc;
    uint32_t z = 0u;
    nvm_dcache_invalidate(0x60006000u, 0x3A000u);
    nvm_cpu_peek(KVS_USER_ADDR, w, 16u);
    rc = nvm_ip_read(KVS_USER_ADDR, ip, 16u); /* raw flash, bypasses BEE */
    for (uint32_t i = 0u; i < 16u; ++i)
        z += (w[i] == 0u) ? 1u : 0u;
    usb_cdc_puts(tag);
    usb_cdc_puts(" ctrl=0x");
    usb_cdc_put_hex32(BEE_CTRL);
    usb_cdc_puts(" status=0x");
    usb_cdc_put_hex32(BEE_STATUS);
    usb_cdc_puts(" kvs=");
    usb_cdc_put_u32((uint32_t)nvm_looks_kvs(w));
    usb_cdc_puts(" z=");
    usb_cdc_put_u32(z);
    usb_cdc_puts(" w=");
    for (uint32_t i = 0u; i < 16u; ++i)
        usb_cdc_put_hex8(w[i]);
    usb_cdc_puts(" iprc=");
    usb_cdc_put_u32((uint32_t)rc);
    (void)ip;
    usb_cdc_puts("\r\n");
}

static void nvm_diag_flush(void) {
    for (uint32_t t = 0u; t < 4000u; ++t) {
        usb_cdc_poll();
        for (volatile uint32_t d = 0u; d < 1500u; ++d) {
        }
        if (g_cdc_tx_head == g_cdc_tx_tail && (USB_EPSTAT & (1u << 18)) == 0u)
            break;
    }
}

static void nvm_diag_kvs_ecb(uint32_t *sum_out, uint32_t *len_out, int dump) {
    const uint32_t base = 0x60028000u; /* all KVS partitions */
    const uint32_t end = 0x60040000u;
    uint32_t sum = 0u, n = 0u;
    uint8_t buf[16];

    /* FAC index 1 + BEE region 1, CTR with the recovered nonce. */
    bee_reset_and_ctr_nonce(0);

    for (uint32_t a = base; a < end; a += 16u) {
        nvm_cpu_peek(a, buf, 16u);
        for (uint32_t i = 0u; i < 16u; ++i)
            sum = (sum + buf[i]) & 0xFFFFFFFFu;
        if (dump) {
            usb_cdc_puts("K ");
            usb_cdc_put_hex32(a);
            usb_cdc_puts(":");
            for (uint32_t i = 0u; i < 16u; ++i) {
                usb_cdc_puts(" ");
                usb_cdc_put_hex8(buf[i]);
            }
            usb_cdc_puts("\r\n");
            if ((++n & 63u) == 0u) {
                nvm_diag_flush();
                for (volatile uint32_t d = 0u; d < 400000u; ++d) {
                }
            }
        }
    }
    *sum_out = sum;
    *len_out = end - base;
    if (dump)
        nvm_diag_flush();
}

static void nvm_diag_dump_range(uint32_t base, uint32_t end) {
    uint32_t sum = 0u, n = 0u;
    uint8_t buf[16];
    for (uint32_t a = base; a < end; a += 16u) {
        nvm_cpu_peek(a, buf, 16u);
        usb_cdc_puts("D ");
        usb_cdc_put_hex32(a);
        usb_cdc_puts(":");
        for (uint32_t i = 0u; i < 16u; ++i) {
            usb_cdc_puts(" ");
            usb_cdc_put_hex8(buf[i]);
            sum = (sum + buf[i]) & 0xFFFFFFFFu;
        }
        usb_cdc_puts("\r\n");
        if ((++n & 63u) == 0u) {
            nvm_diag_flush();
            for (volatile uint32_t d = 0u; d < 400000u; ++d) {
            }
        }
    }
    usb_cdc_puts("DSUM=0x");
    usb_cdc_put_hex32(sum);
    usb_cdc_puts(" LEN=");
    usb_cdc_put_u32(end - base);
    usb_cdc_puts("\r\n");
    nvm_diag_flush();
}

static void nvm_diag_dump_bl(void) {
    nvm_diag_dump_range(0x60800000u, 0x60820000u); /* Slot-B boot loader */
}

static void nvm_diag_dump_rom(void) {
    nvm_diag_dump_range(0x00200000u, 0x00220000u); /* mask BootROM */
}

static void nvm_diag_enter_sdp(void) {
    /* RT1060: g_bootloaderTree = *(0x0020001C); entry = {version, copyright,
     * runBootloader}.  arg 0xEB100000 = tag 0xEB, bootMode 1 (serial
     * downloader), interface auto.  ROM writes SRC GPR3 and soft-resets, so
     * the BootROM re-enumerates as 1fc9:0135 without touching the buttons. */
    typedef struct {
        const uint32_t version;
        const char *copyright;
        void (*runBootloader)(void *arg);
    } bootloader_api_entry_t;
    bootloader_api_entry_t *tree = *(bootloader_api_entry_t **)0x0020001Cu;
    uint32_t ver = 0u, copy = 0u, run = 0u;

    usb_cdc_puts("S tree=0x");
    usb_cdc_put_hex32((uint32_t)tree);
    if (tree) {
        ver = tree->version;
        copy = (uint32_t)tree->copyright;
        run = (uint32_t)tree->runBootloader;
        usb_cdc_puts(" ver=0x");
        usb_cdc_put_hex32(ver);
        usb_cdc_puts(" copy=0x");
        usb_cdc_put_hex32(copy);
        usb_cdc_puts(" run=0x");
        usb_cdc_put_hex32(run);
    }
    usb_cdc_puts("\r\nS enter SDP\r\n");
    nvm_diag_flush();
    if (tree && run) {
        uint32_t arg = 0xEB100000u;
        tree->runBootloader(&arg);
    }
    usb_cdc_puts("S failed\r\n");
    nvm_diag_flush();
}

static void bee_reset_and_ctr_nonce(int variant) {
    /* BEE region 1 + FAC index 1 */
    IOMUXC_GPR(20u) = 0x60006000u;
    IOMUXC_GPR(21u) = 0x60040000u;
    IOMUXC_GPR11 = (IOMUXC_GPR11 & ~0x300u) | 0x200u;
    CCM_CCGR4 |= 0xC0u;
    BEE_CTRL &= ~1u;
    for (uint32_t t = 0u; t < 1000000u; ++t) {
        if (BEE_STATUS & 0x100u)
            break;
    }
    /* real soft reset: assert then release SFTRST_N */
    BEE_CTRL = 0x2u; /* CLK_EN=1, SFTRST_N=0 */
    for (volatile uint32_t d = 0u; d < 500000u; ++d) {
    }
    BEE_CTRL = 0x6u; /* CLK_EN=1, SFTRST_N=1 */
    for (uint32_t t = 0u; t < 1000000u; ++t) {
        if (BEE_STATUS & 0x100u)
            break;
    }
    BEE_REGION1_BOT = 0x60006000u;
    BEE_REGION1_TOP = 0x60040000u;
    BEE_ADDR_OFFSET1 = 0u;
    /* nonce recovered from zero-plaintext blocks: DCBF5DD2 777FFEE2 72F70A92 */
    {
        static const uint32_t nv[3][3] = {
            {0xD25DBFDCu, 0xE2FE7F77u, 0x920AF772u},
            {0xDCBF5DD2u, 0x777FFEE2u, 0x72F70A92u},
            {0x920AF772u, 0xE2FE7F77u, 0xD25DBFDCu},
        };
        int v = (variant >= 0 && variant <= 2) ? variant : 0;
        REG32(BEE_BASE + 0x30u) = nv[v][0]; /* CTR_NONCE1_W0 */
        REG32(BEE_BASE + 0x34u) = nv[v][1]; /* CTR_NONCE1_W1 */
        REG32(BEE_BASE + 0x38u) = nv[v][2]; /* CTR_NONCE1_W2 */
        REG32(BEE_BASE + 0x3Cu) = 0u;       /* CTR_NONCE1_W3 */
    }
    BEE_CTRL = 0x4017u; /* CTR + ENABLE + KEY_VALID */
    nvm_dcache_invalidate(0x60006000u, 0x3A000u);
}

static void bee_scan_kvs(void) {
    uint32_t hits = 0u;
    nvm_dcache_invalidate(0x60006000u, 0x3A000u);
    for (uint32_t a = 0x60006000u; a < 0x60040000u; a += 16u) {
        const volatile uint8_t *p = (const volatile uint8_t *)a;
        if (p[0] == 0xCDu && p[1] == 0xABu) {
            usb_cdc_puts("E hit @0x");
            usb_cdc_put_hex32(a);
            usb_cdc_puts(" w=");
            for (uint32_t i = 0u; i < 16u; ++i)
                usb_cdc_put_hex8(p[i]);
            usb_cdc_puts("\r\n");
            if (++hits >= 8u)
                break;
        }
    }
    usb_cdc_puts("E hits=");
    usb_cdc_put_u32(hits);
    usb_cdc_puts("\r\n");
}

static uint32_t bee_ascii_runs(void) {
    uint32_t runs = 0u, cur = 0u;
    for (uint32_t a = 0x60028000u; a < 0x60040000u; ++a) {
        uint8_t c = *(const volatile uint8_t *)a;
        if (c >= 32u && c < 127u) {
            if (++cur == 6u)
                runs++;
        } else
            cur = 0u;
    }
    return runs;
}

static void nvm_diag_bee_enable(void) {
    uint8_t w[16], ip[16];

    usb_cdc_puts("E before:");
    for (uint32_t i = 0u; i < 0x50u; i += 4u) {
        if ((i & 0x0Fu) == 0u)
            usb_cdc_puts("\r\nE  ");
        usb_cdc_put_hex32(REG32(BEE_BASE + i));
        usb_cdc_puts(" ");
    }
    usb_cdc_puts("\r\nE ocotp460=0x");
    usb_cdc_put_hex32(REG32(OCOTP_BASE + 0x460u));
    usb_cdc_puts(" ccgr4=0x");
    usb_cdc_put_hex32(CCM_CCGR4);
    usb_cdc_puts("\r\nE gpr11=0x");
    usb_cdc_put_hex32(IOMUXC_GPR11);
    for (uint32_t r = 0u; r < 4u; ++r) {
        usb_cdc_puts(" r");
        usb_cdc_put_u32(r);
        usb_cdc_puts("=0x");
        usb_cdc_put_hex32(IOMUXC_GPR(18u + 2u * r));
        usb_cdc_puts("/0x");
        usb_cdc_put_hex32(IOMUXC_GPR(19u + 2u * r));
    }
    usb_cdc_puts("\r\n");
    nvm_diag_flush();

    /* E16: real SFTRST_N reset + the recovered CTR nonce; try the word orders. */
    for (int v = 0; v < 3; ++v) {
        bee_reset_and_ctr_nonce(v);
        usb_cdc_puts("E v=");
        usb_cdc_put_u32((uint32_t)v);
        usb_cdc_puts(" ctrl=0x");
        usb_cdc_put_hex32(BEE_CTRL);
        usb_cdc_puts(" status=0x");
        usb_cdc_put_hex32(BEE_STATUS);
        usb_cdc_puts(" ascii=");
        usb_cdc_put_u32(bee_ascii_runs());
        usb_cdc_puts("\r\n");
        nvm_diag_dump_window("E KVS user   ", KVS_USER_ADDR);
        nvm_diag_dump_window("E KVS bt     ", KVS_BT_ADDR);
        nvm_diag_flush();
    }

    usb_cdc_puts("E scan start\r\n");
    nvm_diag_flush();
    bee_scan_kvs();
    nvm_diag_flush();

    usb_cdc_puts("E gpr11_after=0x");
    usb_cdc_put_hex32(IOMUXC_GPR11);
    for (uint32_t r = 0u; r < 4u; ++r) {
        usb_cdc_puts(" r");
        usb_cdc_put_u32(r);
        usb_cdc_puts("=0x");
        usb_cdc_put_hex32(IOMUXC_GPR(18u + 2u * r));
        usb_cdc_puts("/0x");
        usb_cdc_put_hex32(IOMUXC_GPR(19u + 2u * r));
    }
    usb_cdc_puts("\r\n");

    usb_cdc_puts("E after:");
    for (uint32_t i = 0u; i < 0x50u; i += 4u) {
        if ((i & 0x0Fu) == 0u)
            usb_cdc_puts("\r\nE  ");
        usb_cdc_put_hex32(REG32(BEE_BASE + i));
        usb_cdc_puts(" ");
    }
    usb_cdc_puts("\r\n");

    nvm_diag_dump_window("E KVS user   ", KVS_USER_ADDR);
    nvm_diag_dump_window("E KVS bt     ", KVS_BT_ADDR);
    nvm_diag_dump_window("E KVS factory", KVS_FACTORY_ADDR);
    nvm_diag_dump_window("E KVS boot   ", KVS_BOOT_ADDR);
}
static uint8_t g_user_blocked_peer[6], g_user_block_valid = 0u;
#if STADIA_BLE_RECONNECT_FIX
static uint8_t g_radio_sleep_pending = 0u;
#endif
static uint32_t g_user_block_started_us = 0u;
static uint8_t g_user_block_until_reconnect = 0u;

static int bd_addr_eq(const uint8_t a[6], const uint8_t b[6]) {
    for (uint32_t i = 0u; i < 6u; ++i) {
        if (a[i] != b[i])
            return 0;
    }
    return 1;
}

static void bt_link_key_save(const uint8_t bd[6], const uint8_t key[16]) {
    int slot = -1;
    uint8_t host_slot = host_current_slot();
    uint8_t dedicated = g_controller_profile < HOST_CLASSIC_CONTEXTS
                            ? g_host_dedicated_classic[g_controller_profile]
                            : 0u;
    if (host_slot) {
        /* Dedicated slot: write only its own entry. */
        slot = host_slot;
        if (g_controller_profile < HOST_CLASSIC_CONTEXTS)
            g_host_dedicated_classic[g_controller_profile] |= (uint8_t)(1u << host_slot);
    } else {
        /* Legacy slot: same peer keeps its entry, then first free, then
         * round-robin eviction that never touches a dedicated bond. */
        for (int i = 0; i < 4; ++i) {
            if (!(dedicated & (uint8_t)(1u << i)) && g_link_keys[i].valid &&
                bd_addr_eq(g_link_keys[i].bd_addr, bd)) {
                slot = i;
                break;
            }
        }
        if (slot < 0) {
            for (int i = 0; i < 4; ++i) {
                if (!g_link_keys[i].valid) {
                    slot = i;
                    break;
                }
            }
        }
        if (slot < 0)
            slot = (int)host_slot_evict_index(&g_link_key_next, dedicated);
    }
    g_link_keys[slot].valid = 1u;
    for (uint32_t i = 0u; i < 6u; ++i) {
        g_link_keys[slot].bd_addr[i] = bd[i];
        g_last_peer_bd[i] = bd[i];
    }
    g_last_peer_valid = 1u;
    for (uint32_t i = 0u; i < 16u; ++i)
        g_link_keys[slot].link_key[i] = key[i];
    g_bt_link_dirty = 1u;
    if (g_usb_cfg && g_usb_dtr) {
        usb_cdc_puts("BT LINK KEY CACHED slot=");
        usb_cdc_put_u32((uint32_t)slot);
        usb_cdc_puts("\r\n");
    }
}

static int bt_link_key_find(const uint8_t bd[6], uint8_t key_out[16]) {
    uint8_t dedicated = g_controller_profile < HOST_CLASSIC_CONTEXTS
                            ? g_host_dedicated_classic[g_controller_profile]
                            : 0u;
    for (int i = 0; i < 4; ++i) {
        if (host_slot_entry_visible(host_current_slot(), (unsigned)i, dedicated) &&
            g_link_keys[i].valid && bd_addr_eq(g_link_keys[i].bd_addr, bd)) {
            for (uint32_t j = 0u; j < 16u; ++j)
                key_out[j] = g_link_keys[i].link_key[j];
            return 1;
        }
    }
    return 0;
}

static void bt_link_key_clear_peer(const uint8_t bd[6]) {
    uint8_t changed = 0u;
    uint8_t dedicated = g_controller_profile < HOST_CLASSIC_CONTEXTS
                            ? g_host_dedicated_classic[g_controller_profile]
                            : 0u;
    for (int i = 0; i < 4; ++i) {
        if (host_slot_entry_visible(host_current_slot(), (unsigned)i, dedicated) &&
            g_link_keys[i].valid && bd_addr_eq(g_link_keys[i].bd_addr, bd)) {
            g_link_keys[i].valid = 0u;
            for (uint32_t j = 0u; j < 16u; ++j)
                g_link_keys[i].link_key[j] = 0u;
            changed = 1u;
        }
    }
    if (g_last_peer_valid && bd_addr_eq(g_last_peer_bd, bd)) {
        g_last_peer_valid = 0u;
        changed = 1u;
    }
    if (changed && host_current_slot() && g_controller_profile < HOST_CLASSIC_CONTEXTS)
        g_host_dedicated_classic[g_controller_profile] &=
            (uint8_t)~(1u << host_current_slot());
    if (changed)
        g_bt_link_dirty = 1u;
}

static int bt_peer_blocked(const uint8_t bd[6]) {
#if STADIA_BLE_RECONNECT_FIX
    if (g_radio_sleep_pending)
        return 1;
#endif
    if (!g_user_block_valid || !bd_addr_eq(g_user_blocked_peer, bd))
        return 0;
    if (g_user_block_until_reconnect)
        return 1;
    if (!g_ux_timer_ready || (uint32_t)(ux_now_us() - g_user_block_started_us) >= 2000000u) {
        g_user_block_valid = 0u;
        return 0;
    }
    return 1;
}

static void bt_user_disconnect_or_reset(int clear_key) {
#if STADIA_BLE_PROFILE
    if (g_controller_profile == PROFILE_STADIA_BLE) {
        haptics_stop_all();
#if STADIA_BLE_RECONNECT_FIX
        uint8_t off = 0;
        ble_command(0x200a, &off, 1);
#endif
        /* 3 Assistant = disconnect, keep the bond. Only the explicit
         * Stadia+Y reset clears the peer. */
        if (clear_key)
            ble_clear_peer();
        g_user_block_valid = 0;
        const uint8_t *peer =
            g_ble.connected ? g_ble.peer : (g_ble_last_valid ? g_ble_last_peer : 0);
        if (peer) {
            for (unsigned i = 0; i < 6; ++i)
                g_user_blocked_peer[i] = peer[i];
            g_user_block_valid = 1;
            g_user_block_until_reconnect = clear_key ? 0 : 1;
            g_user_block_started_us = ux_now_us();
        }
        if (g_ble.connected) {
            uint8_t d[] = {(uint8_t)g_ble.handle, (uint8_t)(g_ble.handle >> 8), 0x13};
            ble_command(0x0406, d, 3);
        }
        g_ble.cccd_input = 0;
        g_bt.hid_ready = 0;
        if (clear_key) {
            uint8_t on = 1;
            ble_command(0x200a, &on, 1); /* reset -> discoverable */
        }
        if (g_usb_cfg && g_usb_dtr)
            usb_cdc_puts(clear_key ? "BLE PEER RESET (advertising)\r\n"
                                   : "BLE DISCONNECT (bond retained)\r\n");
        return;
    }
#endif
#if STADIA_XBOX_A2DP
    a2dp_clear_stream();
#endif
    haptics_stop_all();
    if (g_bt.reconn_state == 1u && g_last_peer_valid)
        hci_send_cmd_nb(0x0408u, g_last_peer_bd, 6u);
    g_bt.reconn_state = 0u;
    const uint8_t *peer =
        g_bt.connected ? g_bt.peer_bd_addr : (g_last_peer_valid ? g_last_peer_bd : 0);
    g_user_block_until_reconnect = clear_key ? 0u : 1u;
    if (peer) {
        for (uint32_t i = 0u; i < 6u; ++i)
            g_user_blocked_peer[i] = peer[i];
        g_user_block_valid = 1u;
        g_user_block_started_us = ux_now_us();
        if (clear_key)
            bt_link_key_clear_peer(g_user_blocked_peer); /* current profile/current peer ONLY */
    }
    if (clear_key && host_current_slot() && g_link_keys[host_current_slot()].valid)
        /* Dedicated slot reset clears its entry even when the last-peer
         * mirror is empty (e.g. a stranded legacy bond in that entry). */
        bt_link_key_clear_peer(g_link_keys[host_current_slot()].bd_addr);
    if (g_bt.connected) {
        uint8_t disc[3] = {(uint8_t)g_bt.acl_handle, (uint8_t)((g_bt.acl_handle >> 8) & 15u),
                           0x13u};
        hci_send_cmd_nb(0x0406u, disc, sizeof(disc));
    }
    g_bt.hid_ready = 0u;
    uint8_t scan = 3u;
    hci_send_cmd_nb(0x0c1au, &scan, 1u);
    if (g_usb_cfg && g_usb_dtr)
        usb_cdc_puts(
            clear_key
                ? "BT CURRENT PEER RESET (current RAM key cleared; forget/re-pair on host)\r\n"
                : "BT USER DISCONNECT (RAM key retained; reselect mode or console c to "
                  "reconnect)\r\n");
}

static void bt_start_reconnect(void) {
#if STADIA_BLE_PROFILE
    if (g_controller_profile == PROFILE_STADIA_BLE) {
        uint8_t on = 1;
        ble_command(0x200a, &on, 1); /* peripheral advertises; central initiates */
        return;
    }
#endif
    if (!g_last_peer_valid || g_bt.connected || g_bt.reconn_state != 0u || g_radio_muted) {
        return;
    }
    if (bt_peer_blocked(g_last_peer_bd))
        return;
    uint8_t dummy_key[16];
    if (!bt_link_key_find(g_last_peer_bd, dummy_key)) {
        g_last_peer_valid = 0u;
        return;
    }
    /* HCI_Create_Connection (0x0405): page last paired host (Switch 2 / macOS) with allow_role_switch=1 */
    uint8_t p[13];
    for (uint32_t i = 0u; i < 6u; ++i)
        p[i] = g_last_peer_bd[i];
    p[6] = 0x18u;
    p[7] = 0xCCu; /* DM1|DH1|DM3|DH3|DM5|DH5 */
    p[8] = 0x02u; /* Page_Scan_Repetition_Mode R2 */
    p[9] = 0x00u; /* Reserved */
    p[10] = 0x00u;
    p[11] = 0x00u;          /* Clock_Offset unknown */
    p[12] = 0x01u;          /* Allow_Role_Switch = 1 (required by Nintendo Switch) */
    g_bt.reconn_state = 1u; /* PAGING */
    hci_send_cmd_nb(0x0405u, p, 13u);
    if (g_usb_cfg && g_usb_dtr) {
        usb_cdc_puts("BT AUTO-RECONNECT -> PAGING LAST HOST\r\n");
    }
}

/* Reconnect states and the ACL in-flight count used to wait forever on
 * a lost HCI event: a stuck auth/L2CAP step blocked reconnect until
 * reboot, and lost NumberOfCompletedPackets stopped reports on a live
 * link. Deadlines are generous against legitimate host behaviour
 * (paging a sleeping host, security prompts): 15 s paging, 8 s for
 * auth/encrypt/L2CAP steps, 3 s without any ACL completion. */
static void bt_link_timeouts(uint32_t now) {
    static uint8_t prev_state;
    static uint32_t state_since;
    uint8_t state = g_bt.reconn_state;
    if (state != prev_state) {
        prev_state = state;
        state_since = now;
    } else if (state >= 1u && state <= 5u && g_ux_timer_ready &&
               (uint32_t)(now - state_since) > (state == 1u ? 15000000u : 8000000u)) {
        ++g_bt_reconn_timeouts;
        if (state == 1u && g_last_peer_valid)
            hci_send_cmd_nb(0x0408u, g_last_peer_bd, 6u); /* cancel paging */
        if (g_bt.connected) {
            uint8_t disc[3] = {(uint8_t)g_bt.acl_handle,
                               (uint8_t)((g_bt.acl_handle >> 8) & 0x0Fu), 0x13u};
            hci_send_cmd_nb(0x0406u, disc, sizeof(disc));
        }
        g_bt.reconn_state = 0u;
        prev_state = 0u;
        g_bt.hid_ready = 0u;
        if (!g_radio_muted) {
            uint8_t scan_both = 0x03u;
            hci_send_cmd_nb(0x0C1Au, &scan_both, 1u);
        }
        if (g_usb_cfg && g_usb_dtr)
            usb_cdc_puts("BT RECONNECT TIMEOUT -> SCANNING\r\n");
    }
    if (!g_bt.connected || g_bt.acl_in_flight == 0u) {
        g_acl_last_complete_us = now;
    } else if (g_ux_timer_ready &&
               (uint32_t)(now - g_acl_last_complete_us) > 3000000u) {
        ++g_bt_acl_stall_resets;
        g_bt.acl_in_flight = 0u;
        g_acl_last_complete_us = now;
#if STADIA_XBOX_A2DP
        bt_acl_flush();
#endif
        if (g_usb_cfg && g_usb_dtr)
            usb_cdc_puts("BT ACL STALL -> IN-FLIGHT RESET\r\n");
    }
}

static uint32_t bt_link_key_count(void) {
#if STADIA_BLE_PROFILE
    if (g_controller_profile == PROFILE_STADIA_BLE) {
        unsigned keys = 0;
        for (unsigned i = 0; i < 4; ++i)
            if (host_slot_entry_visible(host_current_slot(), i,
                                        g_host_dedicated_ble[g_xbox_ble ? 1u : 0u]))
                keys += g_ble_bonds[i].valid ? 1u : 0u;
        return keys;
    }
#endif
    uint32_t n = 0u;
    uint8_t dedicated = g_controller_profile < HOST_CLASSIC_CONTEXTS
                            ? g_host_dedicated_classic[g_controller_profile]
                            : 0u;
    for (int i = 0; i < 4; ++i) {
        if (host_slot_entry_visible(host_current_slot(), (unsigned)i, dedicated) &&
            g_link_keys[i].valid)
            n++;
    }
    return n;
}

void bt_log_acl_tx(uint16_t cid, const uint8_t *payload, uint16_t plen) {
#if STADIA_BLE_PROFILE
    /* SMP includes plaintext key-distribution material at the HCI boundary.
     * Never route any LE ACL payload through the generic hex logger. */
    if (g_controller_profile == PROFILE_STADIA_BLE)
        return;
#endif
    if (!g_usb_cfg || !g_usb_dtr) {
        return;
    }
    /* Log all signaling/SDP/HID-control/0x21 replies; skip high-rate 0x30 streaming */
    if (cid == g_bt.l2cap_host_cid[2] && plen >= 2u &&
        (payload[1] == 0x30u || (g_controller_profile != PROFILE_SWITCH &&
                                 payload[1] == profile_input_id(g_controller_profile)))) {
        return;
    }
    usb_cdc_puts("ACL TX[");
    usb_cdc_put_hex8((uint8_t)(cid >> 8));
    usb_cdc_put_hex8((uint8_t)(cid & 0xFFu));
    usb_cdc_puts("]:");
    uint32_t n = (plen > 24u) ? 24u : plen;
    for (uint32_t i = 0u; i < n; ++i) {
        usb_cdc_puts(" ");
        usb_cdc_put_hex8(payload[i]);
    }
    if (plen > n) {
        usb_cdc_puts(" ...");
    }
    usb_cdc_puts("\r\n");
}

static void bt_handle_hci_event(const uint8_t *buf, uint32_t len) {
    if (len < 2u) {
        return;
    }
    uint8_t evt = buf[0];
#if STADIA_BLE_PROFILE
    if (g_controller_profile == PROFILE_STADIA_BLE) {
#if STADIA_BLE_SC
        if (evt == 0x0f && len >= 6) {
            ble_sc_command_status(ble_u16(buf + 4), buf[2]);
            return;
        }
        if (evt == 0x0e && len >= 6 &&
            (ble_u16(buf + 3) == 0x2025u || ble_u16(buf + 3) == 0x2026u)) {
            ble_sc_command_status(ble_u16(buf + 3), buf[5]);
            return;
        }
#endif
        if (evt == 0x0e && len >= 6 && buf[3] == 0x18 && buf[4] == 0x20) {
            ble_random_complete(buf, len);
            return;
        }
        if (evt == 0x13) {
            bt_handle_num_completed_packets(buf, len);
            return;
        }
        if (evt == 0x3e && len >= 3) {
#if STADIA_BLE_SC
            if (buf[2] == 8u || buf[2] == 9u) {
                ble_sc_meta(buf + 2, len - 2u);
                return;
            }
#endif
            if (buf[2] == 1 && len >= 21 && buf[3] == 0) {
                uint16_t handle = ble_u16(buf + 4);
                if (buf[6] != 1u || buf[7] > 1u || bt_peer_blocked(buf + 8) ||
                    (g_radio_muted && !ble_usb_settings_allowed(g_wired_input, g_xbox_ble))
#if STADIA_BLE_RECONNECT_FIX
                    || !ble_advertising_allowed(g_radio_sleep_pending, g_user_block_valid,
                                                g_user_block_until_reconnect)
#endif
                ) {
                    uint8_t d[] = {(uint8_t)handle, (uint8_t)(handle >> 8), 0x13};
                    ble_command(0x0406, d, 3);
                    return;
                }
                ble_link_reset(g_bt.bd_addr);
                g_ble.connected = 1;
                g_ble.handle = handle;
                g_ble.type = buf[7];
                ble_copy(g_ble.peer, buf + 8, 6);
                g_bt.connected = 1;
                g_bt.acl_handle = handle;
                ble_copy(g_bt.peer_bd_addr, buf + 8, 6);
            } else if (buf[2] == 5 && len >= 15 && g_ble.connected &&
                       ble_u16(buf + 3) == g_ble.handle)
                ble_ltk_request(buf + 5, ble_u16(buf + 13));
            return;
        }
        if (evt == 8 && len >= 6 && ble_u16(buf + 3) == g_ble.handle) {
            ble_encryption(buf[2] == 0 && buf[5] != 0);
            g_bt.encrypted = g_ble.encrypted;
            return;
        }
        if (evt == 5 && len >= 6) {
            if (g_ble.connected && ble_u16(buf + 3) != g_ble.handle)
                return;
            haptics_stop_all();
            bt_hid_init_state(g_bt.bd_addr);
            uint8_t on = 1;
            ble_command(0x200a, &on, 1);
            return;
        }
        /* Do not log LE SMP/key-bearing data. */
        return;
    }
#endif
    if (evt != 0x13u) {
        log_hci_pkt("HCI EVT:", buf, len);
    }
    if (evt == 0x04u && len >= 12u) {
        /* HCI_Connection_Request -> Accept as Peripheral (role = 0x01) */
        uint8_t p[7];
        for (uint32_t i = 0u; i < 6u; ++i) {
            p[i] = buf[2u + i];
        }
#if STADIA_XBOX_A2DP
        if (g_bt.connected) {
            p[6] = 0x0du;
            hci_send_cmd_nb(0x040au, p, 7u);
            return;
        }
#endif
        if (bt_peer_blocked(p) || g_radio_muted ||
            !host_slot_classic_accept(host_current_slot(), host_slot_occupied(),
                                      host_current_slot() &&
                                          g_link_keys[host_current_slot()].valid &&
                                          bd_addr_eq(g_link_keys[host_current_slot()].bd_addr,
                                                     p))) {
            /* Dedicated slot occupied by another host: reject instead of
             * letting a second host pair over the slot's bond. */
            p[6] = 0x0fu;
            hci_send_cmd_nb(0x040au, p, 7u);
            return;
        }
        p[6] = 0x01u;
        hci_send_cmd_nb(0x0409u, p, 7u);
    } else if (evt == 0x03u && len >= 13u) {
        /* HCI_Connection_Complete */
        if (buf[2] == 0x00u) {
#if STADIA_XBOX_A2DP
            if (g_bt.connected) {
                uint8_t disc[] = {buf[3], (uint8_t)(buf[4] & 15u), 0x13u};
                hci_send_cmd_nb(0x0406u, disc, sizeof(disc));
                return;
            }
#endif
            if (bt_peer_blocked(buf + 5)) {
                uint8_t disc[3] = {buf[3], (uint8_t)(buf[4] & 15u), 0x13u};
                hci_send_cmd_nb(0x0406u, disc, sizeof(disc));
                return;
            }
            g_bt.acl_handle = (uint16_t)buf[3] | ((uint16_t)(buf[4] & 0x0Fu) << 8);
            for (uint32_t i = 0u; i < 6u; ++i) {
                g_bt.peer_bd_addr[i] = buf[5u + i];
            }
            g_bt.connected = 1u;
            uint8_t dummy_key[16];
            if (bt_link_key_find(g_bt.peer_bd_addr, dummy_key)) {
                for (uint32_t i = 0u; i < 6u; ++i)
                    g_last_peer_bd[i] = g_bt.peer_bd_addr[i];
                g_last_peer_valid = 1u;
            }
            if (g_bt.reconn_state == 1u) {
                /* Outgoing reconnect succeeded -> request link authentication */
                g_bt.reconn_state = 2u;
                uint8_t auth[2] = {(uint8_t)(g_bt.acl_handle & 0xFFu),
                                   (uint8_t)((g_bt.acl_handle >> 8) & 0x0Fu)};
                hci_send_cmd_nb(0x0411u, auth, 2u);
            }
        } else if (g_bt.reconn_state == 1u) {
            /* Page timeout / host offline -> return cleanly to open discoverable scan */
            g_bt.reconn_state = 0u;
            if (!g_radio_muted) {
                uint8_t scan_both = 0x03u;
                hci_send_cmd_nb(0x0C1Au, &scan_both, 1u);
            }
            if (g_usb_cfg && g_usb_dtr) {
                usb_cdc_puts("BT AUTO-RECONNECT TIMEOUT status=0x");
                usb_cdc_put_hex8(buf[2]);
                usb_cdc_puts(" -> SCANNING\r\n");
            }
        }
    } else if (evt == 0x05u && len >= 6u) {
        /* HCI_Disconnection_Complete: stop motors, reset state, re-enable scan */
        uint16_t handle = (uint16_t)buf[3] | ((uint16_t)(buf[4] & 15u) << 8);
        if (g_bt.connected && handle != g_bt.acl_handle)
            return;
        haptics_stop_all();
        bt_hid_init_state(g_bt.bd_addr);
        if (!g_radio_muted) {
            uint8_t scan_both = 0x03u;
            hci_send_cmd_nb(0x0C1Au, &scan_both, 1u);
        }
    } else if (evt == 0x06u && len >= 5u) {
        /* HCI_Authentication_Complete */
        if (buf[2] != 0x00u && g_bt.connected) {
            g_bt.reconn_state = 0u;
            int user_reset = bt_peer_blocked(g_bt.peer_bd_addr);
            if (!user_reset)
                bt_link_key_clear_peer(g_bt.peer_bd_addr);
            if (g_usb_cfg && g_usb_dtr) {
                usb_cdc_puts(user_reset ? "BT AUTH ENDED AFTER USER RESET\r\n"
                                        : "BT AUTH FAIL -> EVICTED LINK KEY\r\n");
            }
        } else if (buf[2] == 0x00u && g_bt.connected && g_bt.reconn_state == 2u) {
            /* Authenticated -> enable link encryption */
            g_bt.reconn_state = 3u;
            uint8_t enc[3] = {(uint8_t)(g_bt.acl_handle & 0xFFu),
                              (uint8_t)((g_bt.acl_handle >> 8) & 0x0Fu), 0x01u};
            hci_send_cmd_nb(0x0413u, enc, 3u);
        }
    } else if (evt == 0x08u && len >= 6u) {
#if STADIA_XBOX_A2DP
        uint16_t handle = (uint16_t)buf[3] | ((uint16_t)(buf[4] & 15u) << 8);
        if (g_bt.connected && handle == g_bt.acl_handle) {
            g_bt.encrypted = buf[2] == 0u && buf[5] != 0u;
            if (!g_bt.encrypted) {
                a2dp_clear_stream();
                if (g_a2dp.state == A2DP_STREAMING)
                    g_a2dp.state = A2DP_OPEN;
            }
        }
#endif
        /* HCI_Encryption_Change: open L2CAP HID Control (0x0011) if we initiated reconnect */
        if (buf[2] == 0x00u && buf[5] != 0x00u && g_bt.connected && g_bt.reconn_state >= 1u &&
            g_bt.reconn_state <= 3u && !g_bt.l2cap_open[1]) {
            g_bt.reconn_state = 4u;
            l2cap_send_conn_req(0x0011u, 0x0041u);
            if (g_usb_cfg && g_usb_dtr) {
                usb_cdc_puts("BT AUTO-RECONNECT ENCRYPTED -> OPENING HID\r\n");
            }
        }
    } else if (evt == 0x17u && len >= 8u) {
        /* HCI_Link_Key_Request -> Reply from RAM cache if present, else Negative Reply */
        uint8_t p[22];
        if (bt_link_key_find(&buf[2], &p[6])) {
            for (uint32_t i = 0u; i < 6u; ++i)
                p[i] = buf[2u + i];
            hci_send_cmd_nb(0x040Bu, p, 22u);
            if (g_usb_cfg && g_usb_dtr) {
                usb_cdc_puts("BT LINK KEY HIT -> FAST RECONNECT\r\n");
            }
        } else {
            hci_send_cmd_nb(0x040Cu, &buf[2], 6u);
        }
    } else if (evt == 0x18u && len >= 25u) {
        /* HCI_Link_Key_Notification -> Cache in RAM for same-session reconnect */
        bt_link_key_save(&buf[2], &buf[8]);
    } else if (evt == 0x16u && len >= 8u) {
        /* HCI_PIN_Code_Request -> Reply "0000" */
        uint8_t p[23];
        for (uint32_t i = 0u; i < 6u; ++i) {
            p[i] = buf[2u + i];
        }
        p[6] = 4u;
        p[7] = '0';
        p[8] = '0';
        p[9] = '0';
        p[10] = '0';
        for (uint32_t i = 11u; i < 23u; ++i) {
            p[i] = 0u;
        }
        hci_send_cmd_nb(0x040Du, p, 23u);
    } else if (evt == 0x13u) {
        /* HCI_Number_Of_Completed_Packets */
        bt_handle_num_completed_packets(buf, len);
    } else if (evt == 0x31u && len >= 8u) {
        /* HCI_IO_Capability_Request -> NoInputNoOutput (0x03), OOB=0, Auth=0x04 (General Bonding) */
        uint8_t p[9];
        for (uint32_t i = 0u; i < 6u; ++i) {
            p[i] = buf[2u + i];
        }
        p[6] = 0x03u;
        p[7] = 0x00u;
        p[8] = 0x04u;
        hci_send_cmd_nb(0x042Bu, p, 9u);
    } else if (evt == 0x33u && len >= 8u) {
        /* HCI_User_Confirmation_Request -> Positive Reply (Just Works) */
        hci_send_cmd_nb(0x042Cu, &buf[2], 6u);
    }
}

static void bt_poll_uart(const pro_input_t *in) {
    static uint8_t rx_type = 0u;
    static uint8_t rx_buf[STADIA_XBOX_A2DP ? 2056u : 264u] AUDIO_RAM;
    static uint32_t rx_pos = 0u;
    static uint32_t rx_total = 0u;
    static uint32_t rx_need = 0u;
    static uint32_t generation = 0u;
    static uint32_t rx_last_us = 0u;
    if (generation != g_bt_rx_generation) {
        generation = g_bt_rx_generation;
        rx_type = 0u;
        rx_pos = rx_total = rx_need = 0u;
    }

    lpuart3_drain_rx();
    /* A partial packet with no byte for 50 ms is a lost sync, not a slow
     * radio: drop it and scan for the next packet type. Queued ring
     * bytes count as present, so a busy main loop cannot trip this. */
    if (rx_type != 0u && g_ux_timer_ready && g_rx_tail == g_rx_head &&
        (uint32_t)(ux_now_us() - rx_last_us) > 50000u) {
        rx_type = 0u;
        rx_pos = rx_total = rx_need = 0u;
        ++g_bt_rx_resyncs;
    }
    int rx_got = 0;
    while (g_rx_tail != g_rx_head) {
        uint8_t b = g_rx_ring[g_rx_tail];
        g_rx_tail = (g_rx_tail + 1u) & (BT_RX_RING_SIZE - 1u);
        rx_got = 1;
        if (rx_type == 0u) {
            if (b == 0x04u) {
                rx_type = 0x04u;
                rx_pos = 0u;
                rx_total = 0u;
                rx_need = 2u;
            } else if (b == 0x02u) {
                rx_type = 0x02u;
                rx_pos = 0u;
                rx_total = 0u;
                rx_need = 4u;
            }
            continue;
        }
        rx_total++;
        if (rx_pos < sizeof(rx_buf)) {
            rx_buf[rx_pos++] = b;
        }
        if (rx_type == 0x04u && rx_total == 2u) {
            rx_need = 2u + (uint32_t)rx_buf[1];
        } else if (rx_type == 0x02u && rx_total == 4u) {
            uint16_t acl_len = (uint16_t)rx_buf[2] | ((uint16_t)rx_buf[3] << 8);
            rx_need = 4u + (uint32_t)acl_len;
        }
        if (rx_need > sizeof(rx_buf)) {
            /* Claimed length past the buffer: resync on the next bytes
             * instead of swallowing the stream up to 64 KiB. */
            ++g_bt_acl_oversize;
            ++g_bt_rx_resyncs;
            rx_type = 0u;
            rx_pos = rx_total = rx_need = 0u;
            lpuart3_drain_rx();
            continue;
        }
        if (rx_total >= rx_need) {
            if (rx_total <= sizeof(rx_buf)) {
                if (rx_type == 0x04u) {
                    bt_handle_hci_event(rx_buf, rx_pos);
                } else if (rx_type == 0x02u) {
                    /* Skip flooding CDC with neutral Switch A2 10 keepalive frames */
                    int is_neutral_rumble =
                        (rx_pos == 19u && rx_buf[6] == 0x42u && rx_buf[7] == 0x00u &&
                         rx_buf[8] == 0xA2u && rx_buf[9] == 0x10u && rx_buf[11] == 0x00u &&
                         rx_buf[12] == 0x01u && rx_buf[13] == 0x40u && rx_buf[14] == 0x40u &&
                         rx_buf[15] == 0x00u && rx_buf[16] == 0x01u && rx_buf[17] == 0x40u &&
                         rx_buf[18] == 0x40u);
                    if (!is_neutral_rumble && !STADIA_XBOX_A2DP) {
                        log_hci_pkt("ACL RX:", rx_buf, rx_pos);
                    }
                    bt_handle_acl(rx_buf, rx_pos, in);
                }
            }
            rx_type = 0u;
            rx_pos = 0u;
            rx_total = 0u;
            rx_need = 0u;
        }
        lpuart3_drain_rx();
    }
    if (rx_got && rx_type != 0u)
        rx_last_us = ux_now_us();
}

#if STADIA_XBOX_A2DP
#include "a2dp_output.h"
void a2dp_send(uint16_t cid, const uint8_t *p, uint16_t n) {
    hci_send_acl(cid, p, n);
}
#endif
#if STADIA_BLE_PROFILE
void ble_send(uint16_t cid, const uint8_t *p, uint16_t n) {
#if STADIA_BLE_SC
    ble_send_hci_fragments(cid, p, n);
#else
    hci_send_acl(cid, p, n);
#endif
}
void ble_command(uint16_t opcode, const uint8_t *p, uint8_t n) {
    /* Keep Xbox BLE's settings GATT endpoint discoverable over USB. */
    if (opcode == 0x200au && n == 1u && p && p[0] && g_radio_muted &&
        !ble_usb_settings_allowed(g_wired_input, g_xbox_ble))
        return;
#if STADIA_BLE_RECONNECT_FIX
    if (opcode == 0x200au && n == 1u && p && p[0] &&
        !ble_advertising_allowed(g_radio_sleep_pending, g_user_block_valid,
                                 g_user_block_until_reconnect))
        return;
#endif
    hci_send_cmd_nb(opcode, p, n);
}
uint32_t ble_clock(void) {
    return ux_now_us();
}
uint8_t ble_battery(void) {
    /* Unknown SOC (gauge not answered yet) reports full, not 0%: see
     * profile_battery_percent(). g_bat_soc keeps the last valid reading,
     * so this only covers boot before the first successful poll. */
    return profile_battery_percent(g_bat_soc);
}
#endif

#if STADIA_XBOX_AUDIO_TONE
typedef struct {
    uint32_t frames, elapsed_us, end_csr, fifo_errors;
    uint8_t ran, failed_reg;
    int cleanup_ok;
    const char *result;
} audio_tone_result_t;
static audio_tone_result_t g_tone_result;
static uint8_t g_tone_abort, g_tone_cooldown_valid;
static uint32_t g_tone_cooldown_at;

static void audio_tone_print_result(void) {
    usb_cdc_puts("AUDIO A2 tone=");
    usb_cdc_puts(g_tone_result.ran ? g_tone_result.result : "NOT_RUN");
    usb_cdc_puts(" frames=");
    usb_cdc_put_u32(g_tone_result.frames);
    usb_cdc_puts(" elapsed_us=");
    usb_cdc_put_u32(g_tone_result.elapsed_us);
    usb_cdc_puts(" fifo_errors=");
    usb_cdc_put_u32(g_tone_result.fifo_errors);
    usb_cdc_puts(" csr=0x");
    usb_cdc_put_hex32(g_tone_result.end_csr);
    usb_cdc_puts(" failed_reg=");
    usb_cdc_put_hex8(g_tone_result.failed_reg);
    usb_cdc_puts(" cleanup_ok=");
    usb_cdc_put_u32((uint32_t)g_tone_result.cleanup_ok);
    usb_cdc_puts(" pll_now=0x");
    usb_cdc_put_hex32(TONE_PLL);
    usb_cdc_puts("\r\n");
}

/* During the bounded test the regular game loop is paused. USB/BT RX keep
 * draining, q aborts, and other typed commands are discarded (no queued tones).
 * Bluetooth must already be disconnected before the test is allowed. */
static void audio_tone_service(void) {
    usb_cdc_poll();
    lpuart3_drain_rx();
    uint8_t ch;
    while (usb_cdc_getc(&ch) == 0)
        if (ch == 'q')
            g_tone_abort = 1u;
}
static int audio_tone_io_wait(void *ctx, uint32_t ms) {
    (void)ctx;
    uint32_t at = ux_now_us();
    for (uint32_t tries = 0u; tries < 1000000u; ++tries) {
        audio_tone_service();
        if (g_tone_abort)
            return -1;
        if ((uint32_t)(ux_now_us() - at) >= ms * 1000u)
            return 0;
    }
    return -1;
}
static int audio_tone_io_read(void *ctx, uint8_t reg, uint16_t *v) {
    (void)ctx;
    return audio_probe_codec_read(LPI2C1_BASE, reg, v);
}
static int audio_tone_io_write(void *ctx, uint8_t reg, uint16_t v) {
    (void)ctx;
    return audio_tone_codec_write(LPI2C1_BASE, reg, v);
}

static void audio_tone_command(void) {
    if (g_controller_profile != PROFILE_XBOX || !g_ux_timer_ready) {
        usb_cdc_puts("AUDIO A2 refused: Xbox and UX_TIMER=1 required\r\n");
        return;
    }
    if (g_bt.connected || g_bt.reconn_state) {
        usb_cdc_puts("AUDIO A2 refused: disconnect BT first with 3 Assistant clicks (key "
                     "retained), then t\r\n");
        return;
    }
    if (g_tone_cooldown_valid && (uint32_t)(ux_now_us() - g_tone_cooldown_at) < 2000000u) {
        usb_cdc_puts("AUDIO A2 refused: wait 2 seconds before another test\r\n");
        return;
    }
    uint8_t jack = 0u;
    uint16_t id = 0u;
    i2c_ensure_bus(0u);
    if (lpi2c_read_reg(LPI2C1_BASE, 0x3bu, 0x0bu, &jack) != 0 || !(jack & 8u)) {
        usb_cdc_puts("AUDIO A2 refused: no confirmed inserted jack\r\n");
        return;
    }
    if (audio_probe_codec_read(LPI2C1_BASE, 0u, &id) != 0 || id != 0x8904u) {
        usb_cdc_puts("AUDIO A2 refused: WM8904 ID not confirmed\r\n");
        return;
    }
    usb_cdc_puts("AUDIO A2 LOCAL TEST: fixed low level; L 1kHz then R 1kHz; q abort; NO A2DP\r\n");
    haptics_stop_all();
    g_tone_abort = 0u;
    g_tone_result =
        (audio_tone_result_t){.ran = 1u, .failed_reg = 0xffu, .cleanup_ok = 1, .result = "SETUP"};
    audio_tone_hw_t hw;
    int rc = audio_tone_hw_begin(&hw);
    if (rc) {
        g_tone_result.result = rc == -2 ? "CLOCK_BUSY" : "PLL_LOCK_TIMEOUT";
        audio_tone_print_result();
        return;
    }
    audio_tone_codec_io_t io = {0, audio_tone_io_read, audio_tone_io_write, audio_tone_io_wait};
    if (audio_tone_codec_prepare(&io, &g_tone_result.failed_reg) != 0) {
        g_tone_result.result = g_tone_abort ? "ABORTED" : "CODEC_SETUP_FAILED";
        goto stop;
    }
    /* Fill zero warm-up samples before enabling TX. Unmute while TX is still
     * stopped: no blocking I2C transaction can starve the running FIFO here. */
    for (unsigned i = 0u; i < 16u; ++i) {
        audio_tone_hw_frame(0, 0);
        ++g_tone_result.frames;
    }
    if (audio_tone_codec_unmute(&io) != 0) {
        g_tone_result.result = "UNMUTE_FAILED";
        goto stop;
    }
    TONE_TCSR = TONE_TCSR_ENABLE | TONE_TCSR_ERRORS;
    uint32_t start = ux_now_us(), service_at = start, jack_at = start, progress_at = start;
    g_tone_result.result = "OK_LOCAL_ONLY";
    for (uint32_t tries = 0u; tries < 10000000u; ++tries) {
        uint32_t now = ux_now_us();
        uint32_t used = audio_tone_hw_fifo();
        if (used > 32u) {
            g_tone_result.result = "FIFO_POINTER_INVALID";
            break;
        }
        /* Empty after the final zero tail is normal, including a subsequent
         * underflow flag if the final word drained before this poll. */
        if (g_tone_result.frames == AUDIO_TONE_TOTAL && used == 0u)
            break;
        if ((TONE_TCSR & TONE_TCSR_ERRORS) != 0u) {
            ++g_tone_result.fifo_errors;
            g_tone_result.result = "SAI_FIFO_OR_SYNC_ERROR";
            break;
        }
        if ((uint32_t)(now - start) >= 2000000u) {
            g_tone_result.result = "STREAM_DEADLINE";
            break;
        }
        if (g_tone_abort) {
            g_tone_result.result = "ABORTED";
            break;
        }
        if (g_tone_result.frames < AUDIO_TONE_TOTAL && used <= 30u) {
            int16_t l, r;
            audio_tone_frame(g_tone_result.frames, &l, &r);
            audio_tone_hw_frame(l, r);
            ++g_tone_result.frames;
            progress_at = now;
            continue; /* refill FIFO before servicing USB or reading jack */
        }
        if ((uint32_t)(now - progress_at) >= 100000u) {
            g_tone_result.result = "SAI_NO_PROGRESS";
            break;
        }
        if ((uint32_t)(now - service_at) >= 1000u) {
            audio_tone_service();
            service_at = now;
        }
        if ((uint32_t)(now - jack_at) >= 20000u) {
            if (lpi2c_read_reg(LPI2C1_BASE, 0x3bu, 0x0bu, &jack) != 0 || !(jack & 8u)) {
                g_tone_result.result = "JACK_REMOVED_OR_READ_FAILED";
                break;
            }
            jack_at = now;
        }
    }
    g_tone_result.elapsed_us = ux_now_us() - start;
    if (g_tone_result.frames != AUDIO_TONE_TOTAL && g_tone_result.result[0] == 'O')
        g_tone_result.result = "STREAM_ITERATION_LIMIT";
stop:
    g_tone_result.end_csr = TONE_TCSR;
    /* Stop after a zero tail in the successful case; mute/power down even after
     * partial startup or underflow. No audio state survives into main-loop sleep. */
    TONE_TCSR = 0u;
    g_tone_result.cleanup_ok = audio_tone_codec_stop(&io) == 0;
    audio_tone_hw_restore(&hw);
    g_tone_cooldown_valid = 1u;
    g_tone_cooldown_at = ux_now_us();
    audio_tone_print_result();
}
#endif

static uint8_t g_led_logical[4], g_led_written[4], g_led_written_valid = 0u;
/* Tournament lock toggle feedback: blink until this time, orange when the
 * lock just engaged, white when it released. */
static uint32_t g_lock_led_until;
static uint8_t g_lock_led_locked;
static uint32_t g_led_written_base;
static uint8_t g_led_written_addr;
static uint8_t g_led_retry_wait = 0u;
static uint32_t g_led_retry_us, g_led_retry_ticks;
static uint32_t g_led_last_write_us;
static led_phase_t g_led_phase_player, g_led_phase_cal;

/* now is the caller's time snapshot. Unforced renders (the main loop)
 * coalesce I2C writes to ~30 Hz: every LED pattern phase is >=120 ms,
 * and a host streaming DualSense lightbar colours would otherwise put
 * four blocking I2C writes into as many loop passes as it sends. */
static void lp5562_render(uint32_t base, uint8_t addr, uint32_t now, int force) {
    if (g_led_retry_wait) {
        if (g_ux_timer_ready ? (uint32_t)(now - g_led_retry_us) < 20000u
                             : (uint32_t)(DIAG_STATUS->ticks - g_led_retry_ticks) < 1024u)
            return;
        g_led_retry_wait = 0u;
    }
    uint8_t desired[4], orange = 0u, white = 0u;
    int overlay = 0;
    int overlay_final = 0; /* levels are final: manual brightness is off */
    int overlay_min_visible = 1;
    /* Host-assigned player slot: blink white that many times whenever
     * it changes (DualSense pad lights, Switch player LEDs and the
     * Xbox guide-LED mode all land in g_player_index). The slot is the
     * host's enumeration choice, not something the pad can pick; this
     * at least makes "player 2" visible on the pad instead of only in
     * a tester. Below calibration/battery overlays in priority. */
    static uint8_t player_shown;
    static uint32_t player_blink_start;
    int player_blink = 0;
    if (g_ux_timer_ready) {
        if (g_player_index != player_shown) {
            player_shown = g_player_index;
            player_blink_start = now;
            g_led_phase_player.primed = 0u;
        }
        if (player_shown >= 1u && player_shown <= 4u) {
            uint32_t elapsed = now - player_blink_start;
            if (elapsed < (uint32_t)player_shown * 300000u) {
                white = led_phase(&g_led_phase_player, elapsed, 150000u) ? 0u : 255u;
                orange = 0u;
                player_blink = 1;
            }
        }
    }
#if STADIA_A20
    /* Centre calibration blinks amber; range capture alternates amber and
     * white so the two procedures can be told apart. */
    if (g_stick_calibrating) {
        orange = led_phase(&g_led_phase_cal, now, 250000u) ? 255u : 0u;
        white = 0u;
        overlay = 1;
    } else if (g_range_capture.active) {
        uint8_t ph = led_phase(&g_led_phase_cal, now, 250000u);
        orange = ph ? 255u : 0u;
        white = ph ? 0u : 255u;
        overlay = 1;
    } else
#endif
        if (g_ux_timer_ready && (int32_t)(g_lock_led_until - now) > 0) {
        uint8_t ph = (uint8_t)((now / 150000u) & 1u);
        orange = g_lock_led_locked && !ph ? 255u : 0u;
        white = !g_lock_led_locked && !ph ? 255u : 0u;
        overlay = 1;
    } else if (g_ux_timer_ready && host_slot_led_step(&g_host_led, now, &orange, &white)) {
        overlay = 1;
    } else if (player_blink) {
        overlay = 1;
    } else if (g_ux_timer_ready &&
               led_charge_indication(g_chg_reg08, g_bat_soc, now,
                                     (g_options & STADIA_OPT_BATTERY_ALERT) != 0u, &orange,
                                     &white)) {
        /* Charging (or a low battery) owns the light at its own levels:
         * the manual brightness setting does not dim it. */
        overlay = 1;
        overlay_final = 1;
    } else if ((g_options & STADIA_OPT_BATTERY_ALERT) && g_ux_timer_ready &&
               battery_alert_led(&g_battery_alert, now, &orange)) {
        white = 0u;
        overlay = 1;
    } else if (assistant_ui_led(&g_assistant_ui, now, &orange, &white)) {
        overlay = 1;
#if STADIA_A20
    } else if (g_ux_timer_ready &&
               led_pattern(g_a20_tuning[A20_K_LED_PATTERN], now, &orange, &white)) {
        /* A chosen pattern is ambient light: manual brightness, including
         * zero, applies in full. */
        overlay = 1;
        overlay_min_visible = 0;
#endif
    }
    if (overlay) {
        uint32_t scale = overlay_final
                             ? 255u
                             : (g_led_level < LED_LEVEL_COUNT ? k_led_pwm[g_led_level] : 0u);
        if (overlay_min_visible && scale < 64u)
            scale = 64u; /* Explicit UX stays visible at ordinary brightness 0. */
        desired[0] = desired[2] = 0u;
        desired[1] = (uint8_t)(((uint32_t)orange * scale + 127u) / 255u);
        desired[3] = (uint8_t)(((uint32_t)white * scale + 127u) / 255u);
    }
#if STADIA_A15
    else if (g_controller_profile == PROFILE_DS &&
             (g_bt.hid_ready
#if STADIA_A16
              || g_usb_cfg
#endif
              ) &&
             ds_fb.light && !g_radio_sleep_pending) {
        /* PCB's tested channels are amber and white. Map hue to warmth,
         * preserving black/off, rather than promising an RGB lightbar. */
        uint8_t warm = ds_fb.r > ds_fb.b ? ds_fb.r - ds_fb.b : 0;
        uint8_t cool = ds_fb.r - warm;
        if (ds_fb.g > cool)
            cool = ds_fb.g;
        if (ds_fb.b > cool)
            cool = ds_fb.b;
        desired[0] = desired[2] = 0;
        desired[1] = led_scale(warm);
        desired[3] = led_scale(cool);
    }
#endif
    else {
        for (uint32_t i = 0u; i < 4u; ++i)
            desired[i] = led_scale(g_led_logical[i]);
    }
    int fresh = !g_led_written_valid || g_led_written_base != base || g_led_written_addr != addr;
    int changed = fresh;
    for (uint32_t i = 0u; i < 4u; ++i)
        if (g_led_written[i] != desired[i])
            changed = 1;
    if (!changed)
        return;
    if (!force && !fresh && g_ux_timer_ready &&
        (uint32_t)(now - g_led_last_write_us) < 33000u)
        return; /* deferred: the next loop pass renders the latest state */
    static const uint8_t regs[4] = {0x04u, 0x03u, 0x02u, 0x0eu};
    int good = 1;
    for (uint32_t i = 0u; i < 4u; ++i) {
        if (!fresh && g_led_written[i] == desired[i])
            continue;
        if (lpi2c_write_reg(base, addr, regs[i], desired[i]) != 0)
            good = 0;
        g_led_written[i] = desired[i];
    }
    g_led_written_base = base;
    g_led_written_addr = addr;
    g_led_written_valid = (uint8_t)good;
    g_led_last_write_us = now;
    if (!good) {
        g_led_retry_wait = 1u;
        g_led_retry_us = now;
        g_led_retry_ticks = DIAG_STATUS->ticks;
    }
}

static void lp5562_set_logical(uint8_t r, uint8_t g, uint8_t b, uint8_t w) {
    g_led_logical[0] = r;
    g_led_logical[1] = g;
    g_led_logical[2] = b;
    g_led_logical[3] = w;
}

static void lp5562_set_rgbw(uint32_t base, uint8_t addr, uint8_t r, uint8_t g, uint8_t b,
                            uint8_t w) {
    lp5562_set_logical(r, g, b, w);
    lp5562_render(base, addr, ux_now_us(), 1);
}

/* NXP RT1060 CCM_CLPCR errata ERR007265: toggle GPC_IMR2 bit 9 around writes */
static void ccm_set_clpcr(uint32_t val) {
    uint32_t imr2 = GPC_IMR2;
    GPC_IMR2 = imr2 & ~(1u << 9);
    CCM_CLPCR = val;
    GPC_IMR2 = imr2 | (1u << 9);
    __asm__ volatile("dsb sy" ::: "memory");
}

/* Low-power suspend with 100% DTCM + Bluetooth Link Key retention.
 * Keeps PGC_CPU_CTRL = 0 & PGC_MEGA_CTRL = 0 so Cortex-M7 resumes directly
 * after WFI (never triggering BootROM / NOR flash reset).
 * Wakeup source: Stadia button (GPIO2_11, active-LOW -> IRQ 82 in GPC_IMR3). */
static void stadia_enter_sleep(int *has_bt, int has_led, uint32_t i2c_base, uint8_t lp_addr,
                               uint16_t idle_sticks[6], uint8_t mode) {
    watchdog_disable(); /* suspend is unbounded; re-armed on wake below */
    if (mode < 1u || mode > 4u)
        mode = 4u;
#if STADIA_BLE_RECONNECT_FIX
    /* Close the controller's connectable window BEFORE any sleep feedback or
     * audio shutdown. Do not release the user block until physical wake. */
    g_radio_sleep_pending = 1u;
    if (*has_bt) {
        uint8_t off = 0;
        hci_send_cmd_nb(g_controller_profile == PROFILE_STADIA_BLE ? 0x200au : 0x0c1au, &off, 1);
    }
#endif
#if STADIA_XBOX_A2DP
    a2dp_clear_stream();
#endif
    assistant_ui_cancel(&g_assistant_ui);
#if !STADIA_BLE_RECONNECT_FIX
    g_user_block_valid = 0u;
#endif

    /* 1. Stop motors and cleanly disconnect active Bluetooth ACL link */
    haptics_stop_all();
    if (*has_bt && g_bt.connected) {
        uint8_t disc[3] = {
            (uint8_t)(g_bt.acl_handle & 0xFFu), (uint8_t)((g_bt.acl_handle >> 8) & 0x0Fu),
            0x13u /* Remote User Terminated Connection */
        };
        hci_send_cmd_nb(0x0406u, disc, 3u);
    }
    if (g_usb_cfg && g_usb_dtr) {
        usb_cdc_puts("SLEEP ENTER mode=");
        usb_cdc_put_u32(mode);
        usb_cdc_puts(" keys=");
        usb_cdc_put_u32(bt_link_key_count());
        usb_cdc_puts(" (wake: press Stadia)\r\n");
    }

    /* Orange fade/pulse to confirm sleep entry while flushing USB CDC + BT HCI disconnect */
    if (has_led) {
        lp5562_set_rgbw(i2c_base, lp_addr, 0x00u, 0xFFu, 0x00u, 0x00u);
    }
    for (uint32_t w = 0u; w < 60u; ++w) {
        usb_cdc_poll();
        delay_cycles(200000u);
    }
    if (has_led) {
        lp5562_set_rgbw(i2c_base, lp_addr, 0x00u, 0x30u, 0x00u, 0x00u);
    }
    for (uint32_t w = 0u; w < 40u; ++w) {
        usb_cdc_poll();
        delay_cycles(200000u);
    }

    /* 2. Wait until Stadia (GPIO2_11) is released HIGH + ~150 ms debounce so releasing
     *    the sleep chord never immediately wakes the controller. */
    uint32_t high_cnt = 0u;
    for (uint32_t guard = 0u; guard < 5000u && high_cnt < 150u; ++guard) {
        if ((GPIO_PSR(GPIO2_BASE) & (1u << 11)) != 0u) {
            high_cnt++;
        } else {
            high_cnt = 0u;
        }
        delay_cycles(100000u);
    }

    /* 3. Power down all board-level peripherals */
    if (has_led) {
        lp5562_set_rgbw(i2c_base, lp_addr, 0x00u, 0x00u, 0x00u, 0x00u);
        lpi2c_write_reg(i2c_base, lp_addr, 0x00u, 0x00u); /* LP5562 CHIP_EN=0 (~1 uA) */
    }

    /* BCM43458F off: BT_REG_ON=0, BT_DEV_WAKE=0, LPUART3 disabled, UART pins Hi-Z (no back-power) */
    LPUART_CTRL(LPUART3_BASE) = 0u;
    GPIO_DR(GPIO3_BASE) &= ~((1u << 20) | (1u << 27));
    GPIO_GDIR(GPIO3_BASE) |= (1u << 20) | (1u << 27);
    IOMUXC_GPR_GPR(3) &= ~(0xFu << 13);
    GPIO_GDIR(GPIO4_BASE) &= ~(0xFu << 13);
    for (uint32_t i = 0u; i < 4u; ++i) {
        REG32(0x401F8048u + (i * 4u)) = 5u;      /* GPIO_EMC_13..16 -> GPIO4_13..16 */
        REG32(0x401F8238u + (i * 4u)) = 0x0000u; /* Hi-Z input, pulls disabled */
    }
    g_rx_head = 0u;
    g_rx_tail = 0u;
    bt_hid_init_state(g_bt.bd_addr); /* Preserves g_link_keys[4] in DTCM! */

    /* Hall-effect triggers OFF (GPIO2_10 active-LOW -> drive HIGH), ADC1 off */
    GPIO_DR(GPIO2_BASE) |= (1u << 10);
    GPIO_GDIR(GPIO2_BASE) |= (1u << 10);
    ADC_HC0(ADC1_BASE) = 0x1Fu;

    /* FlexPWM4 off (motors stay disabled via GPIO2_16/17 HIGH) */
    REG16(PWM4_BASE + 0x188u) &= (uint16_t)~((1u << 10) | (1u << 11));
    REG16(PWM4_BASE + 0x180u) = 0x0000u;
    haptics_gpio_safe_off();

    /* USB1 & USBPHY1 off */
#if STADIA_A16
    wired_release();
#endif
    usb_cdc_suspend();

    /* Disable LPI2C1 & LPI2C2 masters before gating clocks */
    LPI2C_MCR(LPI2C1_BASE) = 0u;
    LPI2C_MCR(LPI2C2_BASE) = 0u;

    /* 4. Enter Cortex-M7 WAIT / STOP / DEEP STOP with PRIMASK=1 so IRQ 82 wakes WFI
     *    and resumes right after WFI without vectoring into an ISR table. */
    uint32_t primask = 0u;
    __asm__ volatile("mrs %0, PRIMASK" : "=r"(primask));
    __asm__ volatile("cpsid i" ::: "memory");

    /* Arm GPIO2_11 (Stadia) asynchronous Low-Level wakeup */
    GPIO_GDIR(GPIO2_BASE) &= ~(1u << 11);
    GPIO_EDGE_SEL(GPIO2_BASE) &= ~(1u << 11);
    GPIO_ICR1(GPIO2_BASE) &= ~(3u << 22); /* 0b00 = Low Level */
    GPIO_ISR(GPIO2_BASE) = (1u << 11);    /* W1C clear stale flag */
    GPIO_IMR(GPIO2_BASE) |= (1u << 11);

    /* Mask all GPC wakeups while configuring CCM/PMU */
    GPC_IMR1 = 0xFFFFFFFFu;
    GPC_IMR2 = 0xFFFFFFFFu;
    GPC_IMR3 = 0xFFFFFFFFu;
    GPC_IMR4 = 0xFFFFFFFFu;

    /* CRITICAL: Keep CPU and FlexRAM/DTCM powered (no BootROM reset!) */
    GPC_CNTR &= ~(1u << 22);
    PGC_MEGA_CTRL = 0u;
    PGC_CPU_CTRL = 0u;

    /* Save & gate peripheral clocks during WAIT/STOP (0b01 = ON in RUN, OFF in WAIT/STOP) */
    volatile uint32_t *const ccgr_regs[7] = {&CCM_CCGR0, &CCM_CCGR1, &CCM_CCGR2, &CCM_CCGR3,
                                             &CCM_CCGR4, &CCM_CCGR5, &CCM_CCGR6};
    uint32_t saved_ccgr[7];
    for (uint32_t i = 0u; i < 7u; ++i) {
        saved_ccgr[i] = *ccgr_regs[i];
    }

    uint32_t saved_pll_arm = CCM_ANALOG_PLL_ARM;
    uint32_t saved_pll_usb1 = CCM_ANALOG_PLL_USB1;
    uint32_t saved_pll_usb2 = CCM_ANALOG_PLL_USB2;
    uint32_t saved_pll_sys = CCM_ANALOG_PLL_SYS;
    uint32_t saved_pfd_480 = CCM_ANALOG_PFD_480;
    uint32_t saved_pfd_528 = CCM_ANALOG_PFD_528;
    uint32_t saved_cbcdr = CCM_CBCDR;
    uint32_t saved_cbcmr = CCM_CBCMR;
    uint32_t saved_clpcr = CCM_CLPCR;

    for (uint32_t i = 0u; i < 7u; ++i) {
        *ccgr_regs[i] = saved_ccgr[i] & 0x55555555u;
    }

    if (mode == 2u) {
        /* Mode 2 (Safe STOP baseline, -15 mA): power down 480 MHz USB1 PLL */
        CCM_ANALOG_PLL_USB1 =
            (saved_pll_usb1 & ~((1u << 6) | (1u << 12) | (1u << 13))) | (1u << 16);
    } else if (mode >= 3u) {
        /* Mode 3: Mode 2 + switch core to 24 MHz osc_clk & power down ALL PLLs + PFDs
         * Mode 4 (default): Mode 3 + Weak 2P5/1P1 LDOs + PMU_MISC0 STOP_MODE_CONFIG (0x7000) + FET_ODRIVE
         * (Keeps DCDC untouched & 24 MHz XTAL powered so STOP mode wake is 100% reliable!) */
        CCM_CBCMR = (saved_cbcmr & ~(3u << 12)) | (1u << 12); /* PERIPH_CLK2_SEL = osc_clk */
        for (uint32_t t = 0u; t < 100000u && CCM_CDHIPR; ++t) {
        }
        CCM_CBCDR =
            (saved_cbcdr & ~(7u << 27)) | (1u << 25); /* PERIPH_CLK2_PODF=/1, PERIPH_CLK_SEL=1 */
        for (uint32_t t = 0u; t < 100000u && CCM_CDHIPR; ++t) {
        }

        /* Gate PFDs and power down all PLLs */
        REG32(CCM_ANALOG_BASE + 0x104u) = 0x80808080u;             /* PFD_528_SET */
        REG32(CCM_ANALOG_BASE + 0x0F4u) = 0x80808080u;             /* PFD_480_SET */
        REG32(CCM_ANALOG_BASE + 0x004u) = (1u << 16) | (1u << 12); /* PLL_ARM: BYPASS | POWERDOWN */
        REG32(CCM_ANALOG_BASE + 0x034u) = (1u << 16) | (1u << 12); /* PLL_SYS: BYPASS | POWERDOWN */
        REG32(CCM_ANALOG_BASE + 0x038u) = (1u << 13);              /* PLL_SYS: CLR ENABLE */
        CCM_ANALOG_PLL_USB1 =
            (saved_pll_usb1 & ~((1u << 6) | (1u << 12) | (1u << 13))) | (1u << 16);
        CCM_ANALOG_PLL_USB2 =
            (saved_pll_usb2 & ~((1u << 6) | (1u << 12) | (1u << 13))) | (1u << 16);
        REG32(CCM_ANALOG_BASE + 0x074u) = (1u << 16) | (1u << 12); /* PLL_AUDIO */
        REG32(CCM_ANALOG_BASE + 0x0A4u) = (1u << 16) | (1u << 12); /* PLL_VIDEO */
        REG32(CCM_ANALOG_BASE + 0x0E4u) = (1u << 16) | (1u << 12); /* PLL_ENET */

        if (mode >= 4u) {
            /* Enable Weak 2P5 & 1P1 LDOs and disable Strong LDOs + low-power LDO bias */
            PMU_REG_2P5_SET = (1u << 18);
            PMU_REG_2P5_CLR = 1u;
            PMU_REG_1P1_SET = (1u << 18);
            PMU_REG_1P1_CLR = 1u;
            PMU_MISC0_SET = 0x7000u;        /* STOP_MODE_CONFIG + min OSC_I */
            PMU_REG_CORE_SET = 0x20000000u; /* FET_ODRIVE */
        }
    }

    if (mode == 1u) {
        SCB_SCR = 0u;
        ccm_set_clpcr((saved_clpcr & ~3u) | 0x0828063Du);
    } else {
        /* Modes 2..4 use clean STOP (LPM=2, VSTBY=0, SBYOS=0, PGC_CPU_CTRL=0) */
        SCB_SCR = (1u << 2); /* SLEEPDEEP */
        ccm_set_clpcr((saved_clpcr & ~0xFFFu) | 0x08280022u);
    }

    /* Unmask ONLY IRQ 82 (GPIO2_Combined_0_15) in GPC_IMR3 & NVIC_ISER2 */
    GPC_IMR3 = ~(1u << 18);
    NVIC_ICPR2 = (1u << 18);
    NVIC_ISER2 = (1u << 18);
    __asm__ volatile("dsb sy" ::: "memory");

    if ((GPIO_PSR(GPIO2_BASE) & (1u << 11)) != 0u) {
        __asm__ volatile("dsb sy\n\twfi\n\tisb sy" ::: "memory");
    }

    /* 5. Immediate wakeup restore */
    SCB_SCR = 0u;
    GPC_IMR1 = 0xFFFFFFFFu;
    GPC_IMR2 = 0xFFFFFFFFu;
    GPC_IMR3 = 0xFFFFFFFFu;
    GPC_IMR4 = 0xFFFFFFFFu;

    ccm_set_clpcr(saved_clpcr & ~3u);

    if (mode >= 3u) {
        if (mode >= 4u) {
            PMU_REG_2P5_SET = 1u;
            for (uint32_t t = 0u; t < 200000u && ((PMU_REG_2P5 & (1u << 17)) == 0u); ++t) {
            }
            PMU_REG_2P5_CLR = (1u << 18);

            PMU_REG_1P1_SET = 1u;
            for (uint32_t t = 0u; t < 200000u && ((PMU_REG_1P1 & (1u << 17)) == 0u); ++t) {
            }
            PMU_REG_1P1_CLR = (1u << 18);

            PMU_MISC0_CLR = 0x7000u;
            PMU_REG_CORE_CLR = 0x20000000u;
        }

        /* Re-lock PLL_ARM if it was running */
        if ((saved_pll_arm & (1u << 12)) == 0u) {
            CCM_ANALOG_PLL_ARM = (saved_pll_arm & ~(1u << 12)) | (1u << 16);
            for (uint32_t t = 0u; t < 400000u && ((CCM_ANALOG_PLL_ARM & (1u << 31)) == 0u); ++t) {
            }
            CCM_ANALOG_PLL_ARM = saved_pll_arm;
        }
        /* Re-lock PLL_SYS + PFD_528 if it was running */
        if ((saved_pll_sys & (1u << 12)) == 0u) {
            CCM_ANALOG_PLL_SYS = (saved_pll_sys & ~(1u << 12)) | (1u << 16);
            for (uint32_t t = 0u; t < 400000u && ((CCM_ANALOG_PLL_SYS & (1u << 31)) == 0u); ++t) {
            }
            CCM_ANALOG_PLL_SYS = saved_pll_sys;
        }
        CCM_ANALOG_PFD_528 = saved_pfd_528;

        /* Restore core clock mux back to original PLL_ARM/PLL_SYS */
        CCM_CBCDR = saved_cbcdr;
        for (uint32_t t = 0u; t < 100000u && CCM_CDHIPR; ++t) {
        }
        CCM_CBCMR = saved_cbcmr;
        for (uint32_t t = 0u; t < 100000u && CCM_CDHIPR; ++t) {
        }
    }

    for (uint32_t i = 0u; i < 7u; ++i) {
        *ccgr_regs[i] = saved_ccgr[i];
    }
    __asm__ volatile("dsb sy" ::: "memory");

    if (mode >= 2u) {
        /* Re-lock USB1 PLL while bypassed first, then remove bypass & enable USB clocks */
        CCM_ANALOG_PLL_USB1 =
            (saved_pll_usb1 & ~((1u << 6) | (1u << 13))) | (1u << 12) | (1u << 16);
        for (uint32_t t = 0u; t < 400000u; ++t) {
            if (CCM_ANALOG_PLL_USB1 & (1u << 31))
                break;
        }
        CCM_ANALOG_PLL_USB1 = saved_pll_usb1;
        if (mode >= 3u) {
            CCM_ANALOG_PFD_480 = saved_pfd_480;
            if (saved_pll_usb2 & (1u << 12)) {
                CCM_ANALOG_PLL_USB2 =
                    (saved_pll_usb2 & ~((1u << 6) | (1u << 13))) | (1u << 12) | (1u << 16);
                for (uint32_t t = 0u; t < 400000u && ((CCM_ANALOG_PLL_USB2 & (1u << 31)) == 0u);
                     ++t) {
                }
                CCM_ANALOG_PLL_USB2 = saved_pll_usb2;
            }
        }
        CCM_CCGR6 |= (3u << 0); /* Ensure USBOH3 clock enabled */
        __asm__ volatile("dsb sy" ::: "memory");
    }

    /* Disarm GPIO2_11 IRQ & clear NVIC before restoring PRIMASK so no ISR fires */
    GPIO_IMR(GPIO2_BASE) &= ~(1u << 11);
    GPIO_ISR(GPIO2_BASE) = (1u << 11);
    NVIC_ICER2 = (1u << 18);
    NVIC_ICPR2 = (1u << 18);
    __asm__ volatile("dsb sy\n\tisb sy" ::: "memory");
    __asm__ volatile("msr PRIMASK, %0" ::"r"(primask) : "memory");

    /* 6. Immediately sample BQ2742X BEFORE booting BT/LED/Hall/USB to capture true
     *    standby AverageCurrent (0x10) from the sleep window! */
    i2c_ensure_bus(0u);
    uint16_t w_ma_raw = 0u, w_mv = 0u, w_soc = 0xFFFFu;
    int w_ma_ok = (lpi2c_read_u16_le(LPI2C1_BASE, 0x55u, 0x10u, &w_ma_raw) == 0);
    if (!w_ma_ok) {
        bq2742x_wake_pulse();
        delay_cycles(300000u);
        w_ma_ok = (lpi2c_read_u16_le(LPI2C1_BASE, 0x55u, 0x10u, &w_ma_raw) == 0);
    }
    delay_cycles(20000u);
    int w_mv_ok = (lpi2c_read_u16_le(LPI2C1_BASE, 0x55u, 0x04u, &w_mv) == 0 && w_mv >= 2500u &&
                   w_mv <= 5000u);
    delay_cycles(20000u);
    int w_soc_ok = (lpi2c_read_u16_le(LPI2C1_BASE, 0x55u, 0x1Cu, &w_soc) == 0 && w_soc <= 100u);

    g_sleep_count++;
    g_last_sleep_mode = mode;
    g_wake_bat_valid = (uint8_t)((w_ma_ok ? 1u : 0u) | (w_mv_ok ? 2u : 0u) | (w_soc_ok ? 4u : 0u));
    if (w_ma_ok)
        g_wake_bat_ma = (int16_t)w_ma_raw;
    if (w_mv_ok)
        g_wake_bat_mv = w_mv;
    if (w_soc_ok)
        g_wake_bat_soc = w_soc;

    /* 7. Bring peripherals back up cleanly; init USB1 LAST so main loop polls EP0 immediately */
    if (has_led) {
        lpi2c_init(i2c_base);
        lpi2c_write_reg(i2c_base, lp_addr, 0x00u, 0x40u); /* ChipEnable */
        delay_cycles(100000u);
        lpi2c_write_reg(i2c_base, lp_addr, 0x08u, 0x01u); /* InternalClock */
        lpi2c_write_reg(i2c_base, lp_addr, 0x70u, 0x00u); /* Direct PWM */
        lpi2c_write_reg(i2c_base, lp_addr, 0x05u, 0xFFu);
        lpi2c_write_reg(i2c_base, lp_addr, 0x06u, 0xFFu);
        lpi2c_write_reg(i2c_base, lp_addr, 0x07u, 0xFFu);
        lpi2c_write_reg(i2c_base, lp_addr, 0x0Fu, 0xFFu);
        /* Brief solid white wake confirmation */
        lp5562_set_rgbw(i2c_base, lp_addr, 0x00u, 0x00u, 0x00u, 0xFFu);
    }
    adc1_init_sticks(idle_sticks);
#if STADIA_A20
    a20_capture_baseline(g_a20_adc_baseline, idle_sticks);
    a20_restore_centers(idle_sticks, g_stick_center_cal, g_stick_center_calibrated);
#endif
    haptics_gpio_safe_off();
    haptics_pwm_init();
#if STADIA_BLE_RECONNECT_FIX
    g_radio_sleep_pending = 0u;
    g_user_block_valid = 0u;
#endif
    *has_bt = bt_boot_and_advertise(has_led, i2c_base, lp_addr);
    i2c_ensure_bus(0u);
    battery_poll_and_update(0);
    usb_cdc_init();
    uint32_t timer_before = UX_GPT_CNT;
    delay_cycles(20000u);
    if (!g_ux_timer_ready || UX_GPT_CNT == timer_before)
        g_ux_timer_ready = (uint8_t)ux_timer_init();
    ux_rearm_from_buttons();
    g_led_written_valid = 0u;
    watchdog_enable();
}

static void stadia_power_off(int has_bt, int has_led, uint32_t i2c_base, uint8_t lp_addr) {
    watchdog_disable(); /* a failed PMIC kill must not reboot the pad */
#if STADIA_XBOX_A2DP
    a2dp_clear_stream();
#endif
    assistant_ui_cancel(&g_assistant_ui);
    haptics_stop_all();
    if (has_bt && g_bt.connected) {
        uint8_t disc[3] = {
            (uint8_t)(g_bt.acl_handle & 0xFFu), (uint8_t)((g_bt.acl_handle >> 8) & 0x0Fu),
            0x13u /* Remote User Terminated Connection */
        };
        hci_send_cmd_nb(0x0406u, disc, 3u);
    }
    if (g_usb_cfg && g_usb_dtr) {
        usb_cdc_puts("POWER OFF (PMIC_KILL)\r\n");
    }
    if (has_led) {
        lp5562_set_rgbw(i2c_base, lp_addr, 0xFFu, 0x00u, 0x00u, 0x00u);
    }
    for (uint32_t w = 0u; w < 80u; ++w) {
        usb_cdc_poll();
        delay_cycles(200000u);
    }
    if (has_led) {
        lp5562_set_rgbw(i2c_base, lp_addr, 0x00u, 0x00u, 0x00u, 0x00u);
    }
    /* Stock PMIC_KILL sequence (slot_a_bruce.bin @ 0x600510c0):
     * drive GPIO4_03 (GPIO_EMC_03) LOW, then GPIO4_02 (GPIO_EMC_02, PMIC_KILL) HIGH. */
    IOMUXC_GPR_GPR(3) &= ~((1u << 2) | (1u << 3));
    REG32(0x401F8020u) = 5u; /* GPIO_EMC_03 -> GPIO4_03 */
    REG32(0x401F8210u) = 0x10B0u;
    REG32(0x401F801Cu) = 5u; /* GPIO_EMC_02 -> GPIO4_02 (PMIC_KILL) */
    REG32(0x401F820Cu) = 0x10B0u;
    GPIO_DR(GPIO4_BASE) &= ~(1u << 3);
    GPIO_GDIR(GPIO4_BASE) |= (1u << 3);
    delay_cycles(50000u);
    GPIO_DR(GPIO4_BASE) |= (1u << 2);
    GPIO_GDIR(GPIO4_BASE) |= (1u << 2);
    while (1) {
        __asm__ volatile("nop");
    }
}

/* The Google bootloader runs with the data cache enabled.  Our USB DMA
 * descriptors live in OCRAM (0x20200000), so a write-back cache leaves the
 * controller reading stale zeros: the device attaches, but every descriptor
 * request fails.  Run the application uncached.  Returns 1 if DC was on. */
static uint32_t cache_disable_for_dma(void) {
    uint32_t ccr = REG32(0xE000ED14u);
    if ((ccr & (1u << 16)) == 0u) {
        return 0u;
    }
    REG32(0xE000ED14u) = ccr & ~(1u << 16);
    __asm__ volatile("dsb sy\n\tisb sy" ::: "memory");
    REG32(0xE000ED84u) = 0u; /* CSSELR: data cache, level 0 */
    __asm__ volatile("dsb sy" ::: "memory");
    uint32_t ccsidr = REG32(0xE000ED80u);
    uint32_t ways = ((ccsidr >> 3) & 0x3FFu) + 1u;
    uint32_t sets = ((ccsidr >> 13) & 0x7FFFu) + 1u;
    for (uint32_t s = 0u; s < sets; ++s) {
        for (uint32_t w = 0u; w < ways; ++w) {
            REG32(0xE000EF60u) = (s << 5) | (w << 30); /* DCISW */
        }
    }
    __asm__ volatile("dsb sy\n\tisb sy" ::: "memory");
    return 1u;
}

/* A fault must not leave the unit silent: request a system reset so the
 * bootloader can fall back to Slot B and the failure stays observable. */
static void fault_reset(void) {
#if STADIA_NOR_SMOKE || STADIA_NOR_TRACE
    /* Diagnostic build: report where we died, then keep reporting forever.
     * Encoding (unambiguous):
     *   three ~0.8 s buzzes     = "fault report follows" banner
     *   1.5 s pause
     *   N x 250 ms pulses       = digit A: step + 1
     *   1.5 s pause
     *   M x 250 ms pulses       = digit B: 1 Bus / 2 Usage / 3 MemManage
     *                                       4 HardFault / 5 no CFSR bits
     *   3 s pause, then repeat.  Watchdogs are serviced so the report cannot
     *   disappear behind a reboot. */
    haptics_gpio_safe_off();
    haptics_pwm_init();
    uint32_t stage = g_smoke_stage + 1u;
    if (stage > 12u)
        stage = 12u;
    uint32_t cfsr = REG32(0xE000ED28u); /* MMFSR[7:0] BFSR[15:8] UFSR[31:16] */
    uint32_t cls = 5u;
    if (cfsr & 0x000000FFu)
        cls = 3u;
    else if (cfsr & 0x0000FF00u)
        cls = 1u;
    else if (cfsr & 0xFFFF0000u)
        cls = 2u;
    else if (REG32(0xE000ED2Cu) & 0x40000000u)
        cls = 4u; /* HFSR.FORCED */
    for (;;) {
        /* Banner: three unmistakable ~0.8 s buzzes = "a fault report follows",
         * so the short step pulses before it are never mistaken for digits. */
        diag_buzz(3u, 800000u, 500000u);
        diag_delay_us(1500000u);
        diag_buzz(stage, 250000u, 250000u); /* digit A: step + 1 */
        diag_delay_us(1500000u);
        diag_buzz(cls, 250000u, 250000u); /* digit B: fault class */
        diag_delay_us(3000000u);
        smoke_kick_watchdogs();
    }
#else
    REG32(0xE000ED0Cu) = 0x05FA0004u; /* AIRCR.SYSRESETREQ */
    for (;;)
        __asm__ volatile("wfi");
#endif
}

/* A RAM/SDP boot inherits a live USB1 PLL and USBOH3 clock gate from the ROM.
 * A cold NOR boot does not. Matches the verified cold-boot sequence in
 * stadia-fw-next/board/usb1_device.c: POWER is active-high, so start powered
 * and bypassed, wait for lock, then enable the PLL and the USB clock output. */
static void usb_clock_init(void) {
#if STADIA_NOR_TRACE
    smoke_buzz(1u, 6000000u, 6000000u); /* 4a: entered usb_clock_init */
    delay_cycles(30000000u);
#endif
    /* The verified reference enables the USBOH3/PHY clock gates before any
     * PLL or PHY register access; a gated access can stall the AHB. */
    CCM_CCGR6 |= 3u;
    __asm__ volatile("dsb sy" ::: "memory");
#if STADIA_NOR_TRACE
    smoke_buzz(1u, 6000000u, 6000000u); /* 4b: USB clock gate on */
    delay_cycles(30000000u);
#endif
    uint32_t pll = CCM_ANALOG_PLL_USB1;
#if STADIA_NOR_TRACE
    smoke_buzz(1u, 6000000u, 6000000u); /* 4c: PLL register readable */
    delay_cycles(30000000u);
#endif
    if ((pll & ((1u << 31) | (1u << 13) | (1u << 6))) == ((1u << 31) | (1u << 13) | (1u << 6)) &&
        (pll & (1u << 12)) && !(pll & (1u << 16))) {
        return; /* already running */
    }
    /* Standard MCUXpresso sequence: assert POWER|ENABLE|EN_USB_CLKS in one
     * write through the SET alias, wait for lock, then drop BYPASS.  The
     * "powered but disabled, then bypass" dance in the reference was only
     * ever exercised where the ROM had already started this PLL. */
    REG32(CCM_ANALOG_BASE + 0x014u) = (1u << 12) | (1u << 13) | (1u << 6);
#if STADIA_NOR_TRACE
    smoke_buzz(1u, 6000000u, 6000000u); /* 4d: POWER|ENABLE|EN_USB_CLKS set */
    delay_cycles(30000000u);
#endif
    uint32_t t = 4000000u;
    while (!(CCM_ANALOG_PLL_USB1 & (1u << 31)) && --t) {
    }
#if STADIA_NOR_TRACE
    smoke_buzz(1u, 6000000u, 6000000u); /* 4e: lock wait finished */
    delay_cycles(30000000u);
#endif
    REG32(CCM_ANALOG_BASE + 0x018u) = (1u << 16); /* clear BYPASS */
#if STADIA_NOR_TRACE
    smoke_buzz(1u, 6000000u, 6000000u); /* 4f: PLL running */
    delay_cycles(30000000u);
#endif
    __asm__ volatile("dsb sy" ::: "memory");
}

static void disable_watchdogs(void) {
    /* WDOG1/2 are 16-bit: service them (WSR unlock sequence) before touching
     * the control register, then clear WDE (bit 2). */
    WDOG1_WSR = 0x5555u;
    WDOG1_WSR = 0xAAAAu;
    WDOG2_WSR = 0x5555u;
    WDOG2_WSR = 0xAAAAu;
    WDOG1_WCR = (uint16_t)(WDOG1_WCR & ~(1u << 2));
    WDOG2_WCR = (uint16_t)(WDOG2_WCR & ~(1u << 2));
    /* RTWDOG (WDOG3) stays off during boot; watchdog_enable() arms it
     * once the main loop is reached. */
    watchdog_disable();
}

/* Switch the host slot of the current identity. Slots 2-4 are separate
 * BD_ADDRs, so this reboots the radio exactly like a profile switch
 * (full HCD download) but leaves USB alone: the wired identity, serial
 * and Steam GUID do not change. Selection is persisted before the radio
 * reboot; if that save fails the switch still applies in RAM and the
 * old selection returns on the next boot. */
static void host_slot_switch(int direction, int *has_bt, int has_led, uint32_t i2c_base,
                             uint8_t lp_addr) {
    uint8_t next = host_slot_step(host_current_slot(), direction);
    host_mirrors_stash();
    if (g_controller_profile == PROFILE_STADIA_BLE)
        g_host_slot_ble[g_xbox_ble ? 1u : 0u] = next;
    else if (g_controller_profile < HOST_CLASSIC_CONTEXTS)
        g_host_slot_classic[g_controller_profile] = next;
    host_mirrors_load();
    g_user_block_valid = 0u;
    g_user_block_until_reconnect = 0u;
    assistant_ui_cancel(&g_assistant_ui);
    haptics_stop_all();
    if (g_ux_timer_ready)
        host_slot_led_show(&g_host_led, ux_now_us(), next, host_slot_occupied());
    if (g_usb_cfg && g_usb_dtr) {
        usb_cdc_puts("HOST SLOT ");
        usb_cdc_put_u32((uint32_t)next + 1u);
        usb_cdc_puts(host_slot_occupied() ? " (occupied)\r\n" : " (empty, pairing)\r\n");
    }
    if (!*has_bt) {
        /* USB-powered session: radio was never initialised. The new
         * identity applies at the next radio boot. */
#if STADIA_NOR
        (void)nvm_save();
#endif
        return;
    }
    if (g_bt.connected) {
        uint8_t disc[3] = {(uint8_t)g_bt.acl_handle, (uint8_t)((g_bt.acl_handle >> 8) & 15u),
                           0x13u};
        hci_send_cmd_nb(0x0406u, disc, sizeof(disc));
    }
#if STADIA_NOR
    (void)nvm_save(); /* persist selection before the identity changes */
#endif
    *has_bt = bt_boot_and_advertise(has_led, i2c_base, lp_addr);
    if (*has_bt && g_last_peer_valid)
        bt_start_reconnect(); /* Classic pages the slot peer; BLE advertises */
    ux_rearm_from_buttons();
}

static void controller_set_profile(uint8_t target, int *has_bt, int has_led, uint32_t i2c_base,
                                   uint8_t lp_addr) {
#if STADIA_XBOX_A2DP
    a2dp_clear_stream();
#endif
    if (target >= PROFILE_COUNT)
        return;
#if STADIA_A15
    if (target == PROFILE_XBOX)
        return; /* legacy slot used only as selector token */
#endif
    assistant_ui_cancel(&g_assistant_ui);
    g_user_block_valid = 0u;
    if (target == g_controller_profile
#if STADIA_XBOX_BLE
        && (target != PROFILE_STADIA_BLE || g_request_xbox_ble == g_xbox_ble)
#endif
    ) {
        ux_rearm_from_buttons();
        if (g_ux_timer_ready)
            assistant_ui_show(&g_assistant_ui, ux_now_us(), target);
        if (*has_bt && !g_bt.connected)
            bt_start_reconnect();
#if STADIA_NOR
        (void)nvm_save(); /* persist the newly selected identity */
#endif
        return;
    }
    haptics_stop_all();
    if (g_usb_cfg && g_usb_dtr)
        usb_cdc_puts("PROFILE SWITCH: USB/BT will reconnect\r\n");
    if (*has_bt && g_bt.connected) {
        uint8_t disc[3] = {(uint8_t)g_bt.acl_handle, (uint8_t)((g_bt.acl_handle >> 8) & 15u),
                           0x13u};
        hci_send_cmd_nb(0x0406u, disc, sizeof(disc));
    }
#if STADIA_A16
    wired_release();
#endif
    g_usb_holdoff = 20000u; /* ~1.6 s: ignore the detach we cause here */
    usb_cdc_suspend();
    for (uint32_t i = 0u; i < 60u; ++i)
        delay_cycles(200000u);
    if (g_controller_profile != target) {
        a20_profile_store_live(a20_tuning_profile(g_controller_profile, g_xbox_ble));
    }
    host_mirrors_stash();
    g_controller_profile = target;
#if STADIA_XBOX_BLE
    g_xbox_ble = target == PROFILE_STADIA_BLE && g_request_xbox_ble;
#endif
    host_mirrors_load();
#if STADIA_A20
    uint8_t tuning_profile = a20_tuning_profile(g_controller_profile, g_xbox_ble);
    a20_profile_select(tuning_profile);
    g_a20_tuning[0] = g_led_level;
    g_a20_profile_tuning[tuning_profile][0] = g_led_level;
#endif
    *has_bt = bt_boot_and_advertise(has_led, i2c_base, lp_addr);
    usb_cdc_init();
    g_usb_holdoff = 20000u; /* re-enumeration window */
    if (has_led) {
        lp5562_set_rgbw(i2c_base, lp_addr, 0u, g_controller_profile == PROFILE_XBOX ? 0u : 0x80u,
                        0u, g_controller_profile == PROFILE_STADIA ? 0u : 0xffu);
    }
    if (*has_bt && g_last_peer_valid)
        bt_start_reconnect();
    ux_rearm_from_buttons();
    if (g_ux_timer_ready)
        assistant_ui_show(&g_assistant_ui, ux_now_us(), target);
#if STADIA_NOR
    g_nvm_save_wait = 2000u; /* deferred: flash write during re-enumeration */
    nvm_snvs_save(target);   /* RTC-domain copy survives a PMIC kill */
#endif
}

/* Keep the first reset path small and Bruce-compatible.  The vector points
 * here at slot+0x500; the larger application initializer runs only after the
 * FlexRAM and vector base are established. */
#if STADIA_NOR
/* The XIP image runs before any C runtime exists, so the compiler must not
 * emit a prologue: the vector MSP (0x2002b828) is only valid once FlexRAM has
 * been programmed.  This is a byte-for-byte mirror of Bruce's reset path:
 * clear the SRC_GPR6 warm-boot handshake, gate FlexRAM with GPR16, program
 * GPR14/GPR17, re-enable the TCMs, select our vector table, then reload MSP
 * from vector[0] and enter the C initializer. */
__attribute__((section(".text.Reset_Handler"), used, naked)) void Reset_Handler(void) {
    __asm__ volatile("cpsid   i\n\t"
                     "ldr     r0, =0x400f8034\n\t" /* SRC_GPR6: warm-boot handshake */
                     "ldr     r1, [r0]\n\t"
                     "cmp     r1, #1\n\t"
                     "bne     1f\n\t"
                     "movs    r1, #0\n\t"
                     "str     r1, [r0]\n\t"
                     "1:\n\t"
                     "ldr     r0, =0x400ac000\n\t" /* IOMUXC_GPR base */
                     "ldr     r1, =0x00200004\n\t"
                     "str     r1, [r0, #0x40]\n\t" /* GPR16: open FlexRAM config */
                     "dsb     sy\n\t"
                     "isb     sy\n\t"
                     "ldr     r1, [r0, #0x38]\n\t" /* GPR14: TCM sizes */
                     "bic     r1, r1, #0x00ff0000\n\t"
                     "orr     r1, r1, #0x00a80000\n\t"
                     "str     r1, [r0, #0x38]\n\t"
                     "dsb     sy\n\t"
                     "isb     sy\n\t"
                     "ldr     r1, =0xffaaaaaa\n\t"
                     "str     r1, [r0, #0x44]\n\t" /* GPR17: FlexRAM bank map */
                     "dsb     sy\n\t"
                     "isb     sy\n\t"
                     "ldr     r1, =0x00200007\n\t"
                     "str     r1, [r0, #0x40]\n\t" /* GPR16: enable ITCM/DTCM */
                     "dsb     sy\n\t"
                     "isb     sy\n\t"
                     "ldr     r0, =0xe000ed08\n\t" /* SCB->VTOR */
                     "ldr     r1, =0x60040000\n\t"
                     "str     r1, [r0]\n\t"
                     "ldr     r2, [r1]\n\t" /* initial MSP from vector[0] */
                     "msr     MSP, r2\n\t"
                     "isb     sy\n\t"
                     "dsb     sy\n\t"
                     "bl      app_entry\n\t" /* never returns */
                     "2:\n\t"
                     "wfi\n\t"
                     "b       2b\n\t");
}
#else
__attribute__((section(".text.Reset_Handler"), used, noinline)) void Reset_Handler(void) {
    app_entry();
    for (;;)
        __asm__ volatile("wfi");
}
#endif

static void __attribute__((used, noinline)) app_entry(void) {
#if STADIA_XBOX_A2DP
    __asm__ volatile("cpsid i" ::: "memory");
    for (unsigned i = 0; i < 5u; ++i) {
        REG32(0xe000e180u + i * 4u) = 0xffffffffu;
        REG32(0xe000e280u + i * 4u) = 0xffffffffu;
    }
#endif
#if STADIA_NOR
    /* Match Bruce's first reset-time hardware step.  The vector MSP already
     * points into the 384 KiB DTCM layout selected by the boot chain. */
    uint32_t flexram = REG32(0x400AC038u);
    flexram = (flexram & ~(0xffu << 16)) | (0xa8u << 16);
    REG32(0x400AC038u) = flexram;
    REG32(0x400AC044u) = 0xffaaaaaau;
    __asm__ volatile("dsb sy\n\tisb sy" ::: "memory");
    /* The bootloader may leave VTOR pointing at its own image. Select the
     * application vector table before any peripheral/IRQ setup. */
    REG32(0xe000ed08u) = 0x60040000u;
    /* NOR text executes in place; initialized writable data must be copied to
     * DTCM before C code reads it. */
    uint32_t *src = &__data_load_start__;
    for (uint32_t *dst = &__data_start__; dst < &__data_end__;)
        *dst++ = *src++;
#endif
    for (uint32_t *p = &__bss_start__; p < &__bss_end__; ++p) {
        *p = 0u;
    }

#if STADIA_NOR
    /* The on-flash vector block must stay byte-identical to Bruce so the
     * bootloader accepts the slot, but Bruce's handlers live in code we do not
     * ship. Install a private table in DTCM so faults and IRQs land on real
     * handlers instead of erased flash. */
    static volatile uint32_t ram_vectors[256] __attribute__((aligned(0x400)));
    for (uint32_t i = 0u; i < 256u; ++i)
        ram_vectors[i] = (uint32_t)Default_Handler;
    ram_vectors[0] = (uint32_t)&_estack;
    ram_vectors[1] = (uint32_t)Reset_Handler;
    ram_vectors[2] = (uint32_t)fault_reset; /* NMI */
    ram_vectors[3] = (uint32_t)fault_reset; /* HardFault */
    ram_vectors[4] = (uint32_t)fault_reset; /* MemManage */
    ram_vectors[5] = (uint32_t)fault_reset; /* BusFault */
    ram_vectors[6] = (uint32_t)fault_reset; /* UsageFault */
    ram_vectors[7] = (uint32_t)&ivt;
#if STADIA_XBOX_A2DP
    ram_vectors[72] = (uint32_t)SAI1_Audio_IRQHandler;
#endif
    REG32(0xe000ed08u) = (uint32_t)ram_vectors;
    __asm__ volatile("dsb sy\n\tisb sy" ::: "memory");
    uint32_t dcache_was_on = cache_disable_for_dma();
    (void)dcache_was_on;
#if STADIA_NOR_SMOKE
    /* Staged probe.  1 haptics, 2 USB PLL/gate, 3 USB controller, 4 clocks,
     * 5 DIGPROG/OCOTP, 6 GPT1, 7 watchdogs. */
    disable_watchdogs();
    CCM_CCGR2 |= (3u << 22); /* XBARA1 */
    CCM_CCGR4 |= (3u << 22); /* FlexPWM4 */
    __asm__ volatile("dsb sy" ::: "memory");
    haptics_gpio_safe_off();
    haptics_pwm_init();
    g_smoke_stage = 0u;
    smoke_buzz(1u, 30000000u, 30000000u);
    delay_cycles(180000000u);

    usb_clock_init();
    g_smoke_stage = 1u;
    smoke_buzz(2u, 30000000u, 30000000u);
    delay_cycles(120000000u);

    usb_cdc_init();
    g_smoke_stage = 2u;
    smoke_buzz(3u, 30000000u, 30000000u);
    for (uint32_t i = 0u; i < 15u; ++i) { /* ~1.5 s: let the host enumerate */
        smoke_kick_watchdogs();
        usb_cdc_poll();
        delay_cycles(60000000u);
    }

    CCM_CCGR0 |= (3u << 12);
    CCM_CCGR1 |= (3u << 16) | (3u << 26) | (3u << 28) | (3u << 30);
    CCM_CCGR2 |= (3u << 6) | (3u << 8) | (3u << 10) | (3u << 26);
    CCM_CCGR3 |= (3u << 12);
    CCM_CCGR4 |= (3u << 2) | (3u << 22);
    CCM_CCGR6 |= (3u << 24);
    __asm__ volatile("dsb sy");
    g_smoke_stage = 3u;
    smoke_buzz(4u, 30000000u, 30000000u);
    delay_cycles(180000000u);

    DIAG_STATUS->magic = 0x53544144u;
    DIAG_STATUS->version = 7u;
    DIAG_STATUS->digprog = REG32(0x400D8260u);
    DIAG_STATUS->ocotp_cfg5 = REG32(0x401F4460u);
    DIAG_STATUS->ticks = 0u;
    g_smoke_stage = 4u;
    smoke_buzz(5u, 30000000u, 30000000u);
    delay_cycles(180000000u);

    g_ux_timer_ready = (uint8_t)ux_timer_init();
    g_smoke_stage = 5u;
    smoke_buzz(6u, 30000000u, 30000000u);
    delay_cycles(180000000u);

    disable_watchdogs();
    g_smoke_stage = 6u;
    smoke_buzz(7u, 30000000u, 30000000u);
    for (;;) {
        smoke_kick_watchdogs();
        usb_cdc_poll();
    }
#endif
#endif

    watchdog_boot_account();
    disable_watchdogs();
#if STADIA_STARTUP_WATCHDOG_MODEL
    startup_watchdog_init(&watchdog_model);
#endif

    /* Enable peripheral clocks: LPUART3, ADC1, GPIO1-4, IOMUXC, XBARA1, FlexPWM4, and LPI2C1-4 */
    CCM_CCGR0 |= (3u << 12);
    CCM_CCGR1 |= (3u << 16) | (3u << 26) | (3u << 28) | (3u << 30);
    CCM_CCGR2 |= (3u << 6) | (3u << 8) | (3u << 10) | (3u << 26);
    CCM_CCGR3 |= (3u << 12);
    CCM_CCGR4 |= (3u << 2) | (3u << 22); /* IOMUXC + PWM4 */
    CCM_CCGR6 |= (3u << 24);
    __asm__ volatile("dsb sy");

#if STADIA_NOR_TRACE
    /* Trace build: haptics are our stage reporter through the full init.
     * Must run after IOMUXC/FlexPWM4 are clocked: touching those blocks with
     * the gate off stalls the AHB and kills the whole beacon. */
    haptics_gpio_safe_off();
    haptics_pwm_init();
    g_smoke_stage = 1u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 1: clocks + haptics up */
    delay_cycles(30000000u);
#endif

    DIAG_STATUS->magic = 0x53544144u; /* "STAD" */
    DIAG_STATUS->version = 7u;
    DIAG_STATUS->digprog = REG32(0x400D8260u);
    DIAG_STATUS->ocotp_cfg5 = REG32(0x401F4460u);
    DIAG_STATUS->ticks = 0u;
    g_ux_timer_ready = (uint8_t)ux_timer_init();
#if STADIA_NOR_TRACE
    g_smoke_stage = 2u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 2: GPT1 timer up */
    delay_cycles(30000000u);
#endif

    haptics_gpio_safe_off();
#if STADIA_NOR_TRACE
    g_smoke_stage = 3u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 3: haptics safe-off done */
    delay_cycles(30000000u);
#endif
#if STADIA_NOR
    /* Restore the persisted profile and bonds before USB descriptors and the
     * radio identity are chosen.  A blank/CRC-bad sector leaves RAM defaults. */
    g_nvm_load_rc = nvm_load();
    {
        uint8_t sp = 0u;
        nvm_snvs_rc = nvm_snvs_load(&sp);
        if (nvm_snvs_rc == 0)
            g_controller_profile = sp;
    }
    host_mirrors_refresh();
#endif
    usb_clock_init();
#if STADIA_NOR_TRACE
    g_smoke_stage = 4u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 4: USB PLL/clock init done */
    delay_cycles(30000000u);
#endif
    usb_cdc_init();
#if STADIA_NOR_SMOKE
    /* NOR bring-up checkpoint: prove XIP, scatter initialization and USB
     * independently of the Bluetooth/I2C/audio startup path. */
    while (1) {
        usb_cdc_poll();
    }
#endif
#if STADIA_NOR_TRACE
    g_smoke_stage = 5u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 5: USB controller init done */
    delay_cycles(30000000u);
    for (uint32_t i = 0u; i < 15u; ++i) { /* ~1.5 s: let the host enumerate */
        smoke_kick_watchdogs();
        usb_cdc_poll();
        delay_cycles(60000000u);
    }
    g_smoke_stage = 6u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 6: enumerate window over */
    delay_cycles(30000000u);
#endif
    /* Decide the session type as early as possible, while the host can still
     * be serviced: usb_cdc_poll() is the only thing that answers enumeration,
     * and nothing below this point polls USB until the main loop.  A real
     * host configures us within a few hundred milliseconds; a charger never
     * does, and must stay a battery session. */
    /* VBUS present at power-on is the reliable "booted from a cable" signal;
     * PORTSC1.CCS can lag the attach and was making this decision flip to
     * "battery" on real cable boots.  The charger reports VBUS in REG08 bit
     * 2 (PG_STAT), so ask it directly. */
    i2c_ensure_bus(0u);
    uint8_t chg08 = 0xFFu;
    int chg08_ok = (lpi2c_read_reg(LPI2C1_BASE, 0x6Bu, 0x08u, &chg08) == 0);
    if (chg08_ok)
        g_chg_reg08 = chg08;
    int vbus_now = chg08_ok && (chg08 & 0x04u) != 0u;
    if (vbus_now || usb_host_present()) {
        /* Give a real host time to enumerate us.  A charger applies VBUS but
         * never configures the device, so it stays a battery session. */
        for (uint32_t i = 0u; i < 2500u; ++i) {
            usb_cdc_poll();
            if (g_usb_cfg)
                break;
            delay_cycles(20000u);
        }
    }
    g_usb_powered_mode = (uint8_t)(g_usb_cfg != 0u);
    g_wired_input = g_usb_powered_mode;
    bq2742x_wake_pulse(); /* Wake BQ2742X before BT HCD download covers ~500 ms settle time */

    uint32_t idle_psr[4] = {0};
    configure_button_gpios(idle_psr);
#if STADIA_NOR_TRACE
    g_smoke_stage = 7u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 7: gauge wake + buttons */
    delay_cycles(30000000u);
#endif

    uint32_t i2c_base = 0u;
    uint8_t lp_addr = 0u;
    int has_led = (probe_lp5562(&i2c_base, &lp_addr) == 0);
#if STADIA_NOR_TRACE
    g_smoke_stage = 8u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 8: LED probe done */
    delay_cycles(30000000u);
#endif
    int has_bt = 0;
    if (g_usb_powered_mode) {
        if (g_usb_dtr)
            usb_cdc_puts("USB-POWERED: Bluetooth left uninitialised\r\n");
    } else {
        has_bt = bt_boot_and_advertise(has_led, i2c_base, lp_addr);
    }
    if (g_usb_dtr) {
        usb_cdc_puts("SESSION usb_cfg=");
        usb_cdc_put_u32(g_usb_cfg);
        usb_cdc_puts(" powered_mode=");
        usb_cdc_put_u32(g_usb_powered_mode);
        usb_cdc_puts(" ccs=");
        usb_cdc_put_u32((uint32_t)usb_host_present());
        usb_cdc_puts(" profile=");
        usb_cdc_put_u32(g_controller_profile);
        usb_cdc_puts(" nvm_load=");
        usb_cdc_put_u32((uint32_t)g_nvm_load_rc);
        usb_cdc_puts(" nvm_save=");
        usb_cdc_put_u32((uint32_t)g_nvm_last_save_rc);
        usb_cdc_puts("\r\n");
    }
#if STADIA_NOR_TRACE
    g_smoke_stage = 9u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 9: Bluetooth boot done */
    delay_cycles(30000000u);
#endif

    uint16_t idle_sticks[6] = {0};
    adc1_init_sticks(idle_sticks);
#if STADIA_A20
    a20_capture_baseline(g_a20_adc_baseline, idle_sticks);
    a20_restore_centers(idle_sticks, g_stick_center_cal, g_stick_center_calibrated);
#endif
#if STADIA_NOR_TRACE
    g_smoke_stage = 10u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 10: ADC done */
    delay_cycles(30000000u);
#endif

    haptics_pwm_init();

    /* Ensure LPI2C1 is ready (without touching LPI2C3/sticks) and take initial battery reading */
    i2c_ensure_bus(0u);
    battery_poll_and_update(0);
    ux_rearm_from_buttons();
#if STADIA_NOR_TRACE
    g_smoke_stage = 11u;
    smoke_buzz(1u, 6000000u, 6000000u); /* step 11: entering main loop */
    delay_cycles(30000000u);
#endif

    pro_input_t in = {.lx = 2048u, .ly = 2048u, .rx = 2048u, .ry = 2048u};
    uint16_t stick_val[6] = {idle_sticks[0], idle_sticks[1], idle_sticks[2],
                             idle_sticks[3], idle_sticks[4], idle_sticks[5]};
    uint32_t last_led_state = 0xFFu;
    uint8_t printed_banner = 0u;
    uint32_t poweroff_hold = 0u;
#if STADIA_A20
    uint32_t calibration_chord_at = 0u, calibration_sum[4] = {0};
    uint8_t calibration_count[4] = {0};
#endif
    uint32_t poweroff_chord_at = 0u;
    uint32_t lock_chord_at = 0u;
    uint8_t lock_chord_latched = 0u;
    uint32_t idle_ticks = 0u;
    led_chord_t light_chord = {0};
    host_slot_chord_t host_chord = {0};
    pair_reset_chord_t reset_chord = {0};
#if STADIA_START_RECONNECT
    start_reconnect_t start_reconnect = {0};
#endif
    uint32_t prev_btn_packed = 0u;
    uint8_t prev_in_sig[WIRELESS_SIGNATURE_SIZE] = {0};
    uint8_t prev_in_sig_valid = 0u;
    button_debounce_t btn_debounce[4] = {{0}};
    led_phase_t led_blink = {0};
    uint32_t battery_step_at = 0u;

    watchdog_enable();
    while (1) {
        /* One time snapshot per pass; every deadline below uses it. */
        uint32_t loop_now = ux_now_us();
        watchdog_kick();
        if (DIAG_STATUS->ticks > 720000u)
            watchdog_stable(); /* ~60 s up: fault counter resets */
        usb_cdc_poll();
        hid_cfg_poll();
#if STADIA_A20
        if (g_a20_led_refresh) {
            g_a20_led_refresh = 0u;
            last_led_state = 0xffu;
        }
        if (g_a20_reset_centers) {
            g_a20_reset_centers = 0u;
            a20_reset_centers(idle_sticks, g_stick_center_cal, g_a20_adc_baseline);
            calibration_chord_at = 0u;
            last_led_state = 0xffu;
        }
#endif
        hall_probe_poll();
#if STADIA_DEBUG_CONSOLE
        if (g_req_sleep_mode != 0u) {
            uint8_t req = g_req_sleep_mode;
            g_req_sleep_mode = 0u;
            stadia_enter_sleep(&has_bt, has_led, i2c_base, lp_addr, idle_sticks, req);
            for (uint32_t i = 0u; i < 6u; ++i)
                stick_val[i] = idle_sticks[i];
            last_led_state = 0xFFu;
            printed_banner = 0u;
            poweroff_hold = 0u;
            idle_ticks = 0u;
            if (has_bt && g_last_peer_valid) {
                bt_start_reconnect();
            }
            continue;
        }
        if (g_req_reconnect != 0u) {
            g_req_reconnect = 0u;
            g_user_block_valid = 0u;
            if (has_bt) {
                bt_start_reconnect();
            }
        }
#endif
        /* Wired-input tracking.  Physical presence (CCS) is what tells us the
         * cable is gone; g_usb_cfg alone never clears on a straight unplug.
         * A charger applies VBUS but never configures us, so it is not an
         * input.  On loss, debounce past bus resets, retire the host state,
         * then either resume Bluetooth search or - for a cable-boot session -
         * power the unit down. */
        uint8_t host_phys = (uint8_t)(usb_host_present() != 0);
        uint8_t usb_input_now = (uint8_t)(g_usb_cfg != 0u && host_phys);
        if (g_usb_holdoff) {
            /* USB is being re-initialised (profile switch or mode restart):
             * a detach here is ours, not the user pulling the cable. */
            if (--g_usb_holdoff) {
                g_usb_input_missing = 0u;
                usb_input_now = g_wired_input;
            }
        }
        if (usb_input_now) {
            g_usb_input_missing = 0u;
            if (!g_wired_input) {
                g_wired_input = 1u;
                g_radio_muted = 1u;
                last_led_state = 0xFFu;
                if (has_bt) {
                    /* Cable-only profiles drop Bluetooth input. Xbox BLE keeps
                     * its GATT settings link, while ble_input() remains gated
                     * by !g_wired_input below so input is still USB-only. */
                    uint8_t xbox_ble_usb =
                        (uint8_t)(g_controller_profile == PROFILE_STADIA_BLE && g_xbox_ble);
                    if (xbox_ble_usb) {
                        /* A cable is an explicit request to use the settings
                         * endpoint, even after an Assistant disconnect. */
                        g_user_block_valid = 0u;
                        g_user_block_until_reconnect = 0u;
                    }
                    uint8_t keep_xbox_ble_link = (uint8_t)(xbox_ble_usb && g_ble.connected);
                    if (g_bt.connected && !keep_xbox_ble_link) {
                        uint8_t disc[3] = {(uint8_t)(g_bt.acl_handle & 0xFFu),
                                           (uint8_t)((g_bt.acl_handle >> 8) & 0x0Fu), 0x13u};
                        hci_send_cmd_nb(0x0406u, disc, 3u);
                    }
                    uint8_t scan_off = 0x00u;
                    hci_send_cmd_nb(0x0C1Au, &scan_off, 1u);
#if STADIA_BLE_PROFILE
                    if (g_controller_profile == PROFILE_STADIA_BLE) {
                        uint8_t advertising = g_xbox_ble ? 1u : 0u;
                        ble_command(0x200au, &advertising, 1u);
                    }
#endif
                    if (g_usb_dtr)
                        usb_cdc_puts(g_xbox_ble ? "USB INPUT -> XBOX BLE SETTINGS AVAILABLE; GAME "
                                                  "INPUT USB-ONLY\r\n"
                                                : "USB INPUT -> BT DISCONNECT + RADIO MUTED\r\n");
                }
            }
        } else if (g_wired_input || g_usb_cfg) {
            g_usb_input_missing++;
            if (g_usb_input_missing >= 4000u) { /* ~320 ms debounce */
                g_usb_input_missing = 0u;
                g_wired_input = 0u;
                if (!host_phys)
                    usb_cdc_clear_host_state(); /* retire stale cfg */
                last_led_state = 0xFFu;
                g_radio_muted = 0u;
                if (g_usb_powered_mode && !host_phys) {
                    stadia_power_off(has_bt, has_led, i2c_base, lp_addr);
                } else if (has_bt) {
                    /* Cable gone: back to Bluetooth. */
                    if (g_last_peer_valid || g_ble_last_valid) {
                        bt_start_reconnect();
                    } else {
                        uint8_t scan_both = 0x03u;
                        hci_send_cmd_nb(0x0C1Au, &scan_both, 1u);
#if STADIA_BLE_PROFILE
                        if (g_controller_profile == PROFILE_STADIA_BLE) {
                            uint8_t adv_on = 1u;
                            ble_command(0x200au, &adv_on, 1u);
                        }
#endif
                    }
                    if (g_usb_dtr)
                        usb_cdc_puts("USB INPUT GONE -> BT RESUMED\r\n");
                }
            }
        }
        if (has_bt) {
            bt_poll_uart(&in);
            bt_link_timeouts(loop_now);
        }
        DIAG_STATUS->ticks += 1u;

        rumble_env_poll_all();
        /* Haptics safety watchdog: auto-stop motors if host stops updating (~10 s) */
        if (g_rumble_wdog > 0u) {
            g_rumble_wdog--;
            if (g_rumble_wdog == 0u) {
                haptics_stop_all();
                if (g_usb_cfg && g_usb_dtr) {
                    usb_cdc_puts("RUMBLE WDOG STOP\r\n");
                }
            }
        }

        /* Low-battery warning: haptic pattern once per level, LED overlay in
         * lp5562_render. Runs only on battery and when the option is on. */
        if (g_ux_timer_ready) {
            int on_batt = !g_usb_cfg && g_chg_reg08 != 0xFFu && (g_chg_reg08 & 0x04u) == 0u;
            uint32_t now = loop_now;
            if (!(g_options & STADIA_OPT_BATTERY_ALERT))
                on_batt = 0;
            (void)battery_alert_update(&g_battery_alert, g_bat_soc, on_batt, now);
            static uint8_t alert_motor;
            int done = 0, motor = battery_alert_motor(&g_battery_alert, now, &done);
            if ((uint8_t)motor != alert_motor && g_rumble_wdog == 0u) {
                alert_motor = (uint8_t)motor;
                haptics_set_motor(0, motor ? 60u : 0u);
                haptics_set_motor(1, motor ? 60u : 0u);
            }
            if (done && alert_motor) {
                alert_motor = 0u;
                if (g_rumble_wdog == 0u) {
                    haptics_stop_all();
                }
            }
        }

        /* Periodic battery poll (~5.5 s interval @ ~12k ticks/s), one
         * register per pass so the I2C reads never stack into one pass. */
        if (g_battery_step_idx != 0u &&
            (!g_ux_timer_ready || (uint32_t)(loop_now - battery_step_at) >= 100u)) {
            battery_step_at = loop_now;
            (void)battery_poll_step();
        }
        if ((DIAG_STATUS->ticks & 65535u) == 0u) {
            if (g_battery_step_idx == 0u) {
                battery_poll_start();
                battery_step_at = loop_now;
            }
#if STADIA_NOR
            /* Persist bond/key changes.  Delayed past the first ~20 s so a
             * flash write can never endanger early boot. */
            if (DIAG_STATUS->ticks > 240000u && g_nvm_fail < 3u) {
                uint32_t sig = nvm_signature();
                if (sig != g_nvm_saved_sig) {
                    int rc = nvm_save();
                    if (rc != 0)
                        g_nvm_fail++;
                    if (g_usb_cfg && g_usb_dtr) {
                        usb_cdc_puts("NVM save rc=");
                        usb_cdc_put_hex32((uint32_t)rc);
                        usb_cdc_puts("\r\n");
                    }
                }
            }
#endif
        }

        if (g_usb_cfg && g_usb_dtr && !printed_banner) {
            printed_banner = 1u;
            usb_cdc_puts("\r\n=== STADIA DTCM CONSOLE READY ===\r\n");
#if STADIA_NOR
            usb_cdc_puts("NVM profile=");
            usb_cdc_put_u32(g_controller_profile);
            usb_cdc_puts(" load=");
            usb_cdc_put_u32((uint32_t)g_nvm_load_rc);
            usb_cdc_puts(" save=");
            usb_cdc_put_u32((uint32_t)g_nvm_last_save_rc);
            usb_cdc_puts(" seq(we/er/pg)=");
            usb_cdc_put_u32((uint32_t)nvm_find_seq(0x06u));
            usb_cdc_puts("/");
            usb_cdc_put_u32((uint32_t)nvm_find_erase_seq());
            usb_cdc_puts("/");
            usb_cdc_put_u32((uint32_t)nvm_find_program_seq());
            usb_cdc_puts(" size=");
            usb_cdc_put_u32((uint32_t)sizeof(nvm_blob_t));
            usb_cdc_puts(" head=");
            for (uint32_t i = 0u; i < 4u; ++i) {
                usb_cdc_put_hex32(g_nvm_dbg[i]);
                usb_cdc_puts(" ");
            }
            {
                uint32_t sr = 0xFFFFFFFFu;
                int srok = nvm_read_status(&sr);
                usb_cdc_puts("sr_ok=");
                usb_cdc_put_u32((uint32_t)srok);
                usb_cdc_puts(" sr=0x");
                usb_cdc_put_hex8((uint8_t)sr);
                uint8_t rb[4] = {0xFFu, 0xFFu, 0xFFu, 0xFFu};
                int ipr = nvm_ip_read(0x60040000u, rb, 4u);
                usb_cdc_puts(" ipread_ok=");
                usb_cdc_put_u32((uint32_t)ipr);
                usb_cdc_puts(" ipread=");
                for (uint32_t i = 0u; i < 4u; ++i)
                    usb_cdc_put_hex8(rb[i]);
                usb_cdc_puts(" lut3=0x");
                usb_cdc_put_hex32(FSPI_LUT(12u));
                usb_cdc_puts(" lut5=0x");
                usb_cdc_put_hex32(FSPI_LUT(20u));
                usb_cdc_puts(" lut9=0x");
                usb_cdc_put_hex32(FSPI_LUT(36u));
                usb_cdc_puts(" intr=");
                for (uint32_t i = 0u; i < 6u; ++i) {
                    usb_cdc_put_hex32(g_fspi_dbg[i]);
                    usb_cdc_puts(" ");
                }
                usb_cdc_puts("snvs_rc=");
                usb_cdc_put_u32((uint32_t)nvm_snvs_rc);
                usb_cdc_puts(" snvs0=0x");
                usb_cdc_put_hex32(SNVS_LPGPR0);
                usb_cdc_puts(" snvs1=");
                usb_cdc_put_u32(SNVS_LPGPR1);
            }
            usb_cdc_puts("\r\n");
#endif
// clang-format off: deeply nested BUILD banner #if chain
#if STADIA_TRIMODE
#if STADIA_XBOX_A2DP
#if STADIA_JACK_AUDIO
#if STADIA_JACK_ROUTE
#if STADIA_START_RECONNECT
#if STADIA_BLE_PROFILE
#if STADIA_BLE_STOCK_REPORT
#if STADIA_BLE_SC
#if STADIA_BLE_RECONNECT_FIX
#if STADIA_ASSISTANT_BRIGHTNESS
            usb_cdc_puts(
#if STADIA_XBOX_BLE
#if STADIA_DS_PC
#if STADIA_MODE_DIAG
#if STADIA_A15
#if STADIA_A16
#if STADIA_A17
#if STADIA_A18
#if STADIA_A19
                "BUILD=quad-audio-a19 (0.10 radial stick deadzone)\r\n"
#elif STADIA_A20
                "BUILD=quad-audio-a20 (no stick deadzone, Assistant+Capture+Stadia calibration)\r\n"
#else
                "BUILD=quad-audio-a18 (5 percent radial stick deadzone)\r\n"
#endif
#else
                "BUILD=quad-audio-a17 (unified wired Stadia, rumble OUT)\r\n"
#endif
#else
                "BUILD=quad-audio-a16 (wired profiles, UAC1 playback)\r\n"
#endif
#else
                "BUILD=quad-audio-a15 (Stadia default, Xbox BLE, DS feedback)\r\n"
#endif
#else
                "BUILD=quad-audio-a14 (j: current mode + diagnostics)\r\n"
#endif
#else
                "BUILD=quad-audio-a13 (PC USB XUSB all modes; Right+B: DualSense basic + A2DP)\r\n"
#endif
#else
                "BUILD=quad-audio-a12 (selector Right+X: Xbox BLE for Windows; RAM-only)\r\n"
#endif
#else
                "BUILD=quad-audio-a11 (Assistant+Dpad brightness; BLE SC/Start resume; RAM-only)\r\n"
#endif
            );
#else
            usb_cdc_puts("BUILD=quad-audio-a10 (BLE Start resume + no advertising before sleep; RAM-only)\r\n");
#endif
#else
            usb_cdc_puts("BUILD=quad-audio-a9 (BLE SC Just Works experiment; no MITM; RAM-only)\r\n");
#endif
#else
            usb_cdc_puts("BUILD=quad-audio-a8 (BLE stock HID map; Legacy SMP only, SC=0; RAM-only)\r\n");
#endif
#else
            usb_cdc_puts("BUILD=quad-audio-a7 (4th Stadia BLE/HOGP, BLE has NO AUDIO; RAM-only)\r\n");
#endif
#else
            usb_cdc_puts("BUILD=classic-audio-a6 (Start reconnect Xbox/Stadia; jack A2DP; RAM-only)\r\n");
#endif
#else
            usb_cdc_puts("BUILD=classic-audio-a5 (jack connects/disconnects A2DP only; experimental; RAM-only)\r\n");
#endif
#else
            usb_cdc_puts("BUILD=classic-audio-a4r1 (START ordering + no-media recovery; no microphone; RAM-only)\r\n");
#endif
#else
            usb_cdc_puts("BUILD=xbox-audio-a3 (experimental A2DP SBC 44.1/48k stereo; RAM-only)\r\n");
#endif
            usb_cdc_puts("AUDIO: j=status, q=stop; select Stadia Xbox Audio as BT audio output; no microphone\r\n");
#elif STADIA_XBOX_AUDIO_TONE
            usb_cdc_puts("BUILD=xbox-audio-a2 (explicit local tone test; NO A2DP; RAM-only)\r\n");
            usb_cdc_puts("AUDIO: j=diagnostics; disconnect BT, then t=quiet local L/R tone, q=abort during test\r\n");
#elif STADIA_XBOX_AUDIO_PROBE
            usb_cdc_puts("BUILD=xbox-audio-a1 (UART/codec probe ONLY; no A2DP or audio playback; RAM-only)\r\n");
            usb_cdc_puts("AUDIO: Xbox starts by default; console j dumps codec/jack/UART diagnostics\r\n");
#else
            usb_cdc_puts("BUILD=trimode-6 (Xbox default; triple-click disconnect retains pairing; RAM-only)\r\n");
#endif
#elif STADIA_PC_GENERIC
            usb_cdc_puts("BUILD=dualmode-pc-hid-1 (generic BT, not native XInput)\r\n");
#endif
            usb_cdc_puts("PROFILE=");
            usb_cdc_puts(controller_profile_name());
            usb_cdc_puts(" (Assistant: hold1s show, 3 clicks disconnect, double-hold3s select; "
                         "Stadia+physical Y resets peer)\r\n");
            usb_cdc_puts("UX_TIMER=");
            usb_cdc_put_u32(g_ux_timer_ready);
            usb_cdc_puts(" (console u reads GPT; console x cycles modes)\r\n");
            usb_cdc_puts("LED=");
            usb_cdc_put_u32(k_led_percent[g_led_level]);
            usb_cdc_puts(STADIA_ASSISTANT_BRIGHTNESS
                             ? "% (Assistant+Up/Down, or console l 0..4)\r\n"
                             : "% (Stadia+Up/Down, or console l 0..4)\r\n");
            usb_cdc_puts("BT=");
            usb_cdc_put_u32((uint32_t)has_bt);
            usb_cdc_puts(" KEYS=");
            usb_cdc_put_u32(bt_link_key_count());
            usb_cdc_puts(" HOST_SLOT=");
            usb_cdc_put_u32((uint32_t)host_current_slot() + 1u);
            usb_cdc_puts(" SLEEP_MODE=");
            usb_cdc_put_u32(g_sleep_mode);
            usb_cdc_puts(" BD=");
            for (int i = 5; i >= 0; --i) {
                usb_cdc_put_hex8(g_bt.bd_addr[i]);
                if (i > 0)
                    usb_cdc_puts(":");
            }
            usb_cdc_puts("\r\n");
            battery_poll_and_update(1);
            sleep_log_last();
        }
        if (!g_usb_dtr) {
            printed_banner = 0u;
        }
        uint32_t p1 = GPIO_PSR(GPIO1_BASE);
        uint32_t p2 = GPIO_PSR(GPIO2_BASE);
        uint32_t p3 = GPIO_PSR(GPIO3_BASE);
        uint32_t p4 = GPIO_PSR(GPIO4_BASE);
        DIAG_STATUS->gpio_psr[0] = p1;
        DIAG_STATUS->gpio_psr[1] = p2;
        DIAG_STATUS->gpio_psr[2] = p3;
        DIAG_STATUS->gpio_psr[3] = p4;

        /* Latch any pin once its pull-up RC filter settles high; press pulls low */
        idle_psr[0] |= p1;
        idle_psr[1] |= p2;
        idle_psr[2] |= p3;
        idle_psr[3] |= p4;

        uint32_t act1 = button_debounce(&btn_debounce[0], (idle_psr[0] & ~p1) & BTN_MASK_GPIO1);
        uint32_t act2 = button_debounce(&btn_debounce[1], (idle_psr[1] & ~p2) & BTN_MASK_GPIO2);
        uint32_t act3 = button_debounce(&btn_debounce[2], (idle_psr[2] & ~p3) & BTN_MASK_GPIO3);
        uint32_t act4 = button_debounce(&btn_debounce[3], (idle_psr[3] & ~p4) & BTN_MASK_GPIO4);

        /* Assistant is now reserved for the non-blocking UX gesture state
         * machine. Old Assistant re-pair, Stadia+Assistant sleep and Stadia+X
         * mode cycling are removed. Keep the distinct emergency hard-off. */
        int stadia_held = (act2 & (1u << 11)) != 0u;
        int asst_held = (act2 & (1u << 14)) != 0u;
        int capture_held = (act2 & (1u << 15)) != 0u;
        int x_held = (act2 & (1u << 2)) != 0u;
        int top_y_held = (act2 & (1u << 3)) != 0u;
        int up_held = (act3 & (1u << 0)) != 0u;
        int down_held = (act3 & (1u << 1)) != 0u;
        int left_held = (act3 & (1u << 2)) != 0u;
        int right_held = (act3 & (1u << 3)) != 0u;

        /* Quick power-off chord: Assistant + Options (Select/Minus) + Menu
         * (Start/Plus), held ~5 s.  Checked before the calibration chord and
         * made mutually exclusive with it, so entering calibration (which
         * only needs 1 s) can never end in an accidental shutdown. */
        int poweroff_chord = asst_held && (act2 & (1u << 13)) != 0u && (act2 & (1u << 12)) != 0u;
        if (poweroff_chord) {
            if (!poweroff_chord_at)
                poweroff_chord_at = loop_now;
            else if ((uint32_t)(loop_now - poweroff_chord_at) >= 5000000u) {
                if (g_usb_cfg && g_usb_dtr)
                    usb_cdc_puts("POWER OFF (CHORD)\r\n");
                stadia_power_off(has_bt, has_led, i2c_base, lp_addr);
            }
        } else
            poweroff_chord_at = 0u;
        /* Tournament lock chord: Capture + Options + Menu held 2 s toggles
         * the lock. Saved at once with the other options; the LED blinks
         * orange for locked, white for unlocked. Latched until the chord
         * is released so one hold toggles once. */
        {
            int lock_chord = capture_held && (act2 & (1u << 13)) != 0u &&
                             (act2 & (1u << 12)) != 0u && !asst_held && !stadia_held;
            if (!lock_chord) {
                lock_chord_at = 0u;
                lock_chord_latched = 0u;
            } else if (!lock_chord_latched) {
                if (!lock_chord_at)
                    lock_chord_at = loop_now;
                else if ((uint32_t)(loop_now - lock_chord_at) >= 2000000u) {
                    lock_chord_latched = 1u;
                    g_options ^= STADIA_OPT_TOURNAMENT_LOCK;
                    (void)nvm_save_options();
                    assistant_ui_cancel(&g_assistant_ui);
                    g_assistant_ui.consume_inputs = 1u;
                    g_lock_led_locked = tournament_locked() ? 1u : 0u;
                    g_lock_led_until = loop_now + 900000u;
                    last_led_state = 0xffu;
                    if (g_usb_cfg && g_usb_dtr)
                        usb_cdc_puts(g_lock_led_locked ? "TOURNAMENT LOCK ON\r\n"
                                                       : "TOURNAMENT LOCK OFF\r\n");
                }
            }
        }
#if STADIA_A20
        if (g_a20_cal_request) {
            g_a20_cal_request = 0u;
            g_stick_calibrating = 1u;
            for (unsigned i = 0; i < 4; i++) {
                calibration_count[i] = 0u;
                calibration_sum[i] = 0u;
            }
            assistant_ui_cancel(&g_assistant_ui);
            g_assistant_ui.consume_inputs = 1u;
            haptics_stop_all();
            last_led_state = 0xffu;
        }
        /* Long Assistant+Capture+Stadia is reserved for center calibration in
         * A20. Sample only the four stick axes; released trigger zero points and
         * their digital hysteresis are deliberately left unchanged. */
        int calibration_chord =
            asst_held && capture_held && stadia_held && !tournament_locked();
        if (calibration_chord && !poweroff_chord) {
            if (!calibration_chord_at)
                calibration_chord_at = loop_now;
            else if (!g_stick_calibrating &&
                     (uint32_t)(loop_now - calibration_chord_at) >= 1000000u) {
                /* A20 consumes the former three-button hard-off chord as an
                 * explicit calibration entry; learned centers stay RAM-only. */
                g_stick_calibrating = 1u;
                calibration_count[0] = calibration_count[1] = calibration_count[2] =
                    calibration_count[3] = 0u;
                calibration_sum[0] = calibration_sum[1] = calibration_sum[2] = calibration_sum[3] =
                    0u;
                assistant_ui_cancel(&g_assistant_ui);
                g_assistant_ui.consume_inputs = 1u;
                haptics_stop_all();
                last_led_state = 0xffu;
                if (g_usb_cfg && g_usb_dtr)
                    usb_cdc_puts("CALIBRATION: keep both sticks centered; sampling centers...\r\n");
            }
        } else
            calibration_chord_at = 0u;
#endif
#if STADIA_START_RECONNECT
        /* Classic reconnect is valid for every classic profile, not just
         * Xbox/Stadia: the link key cache is per profile. */
        int reconnect_profile =
            g_controller_profile == PROFILE_XBOX || g_controller_profile == PROFILE_STADIA ||
            g_controller_profile == PROFILE_SWITCH || g_controller_profile == PROFILE_DS;
        int reconnect_eligible = has_bt && reconnect_profile && !g_bt.connected &&
                                 !g_bt.reconn_state && g_last_peer_valid;
#if STADIA_BLE_RECONNECT_FIX
        if (g_controller_profile == PROFILE_STADIA_BLE)
            reconnect_eligible =
                ble_start_reconnect_eligible(has_bt, g_ble.connected, g_bt.reconn_state,
                                             g_ble_last_valid, g_radio_sleep_pending);
#endif
        if (g_ux_timer_ready &&
            start_reconnect_step(&start_reconnect, loop_now, (act2 & (1u << 13)) != 0u,
                                 reconnect_eligible,
                                 g_wired_input || asst_held || stadia_held || capture_held ||
                                     g_assistant_ui.selecting || g_assistant_ui.consume_inputs)) {
            g_user_block_valid = 0u; /* explicit reconnect after triple-click disconnect */
            bt_start_reconnect();
            if (g_usb_cfg && g_usb_dtr)
                usb_cdc_puts(
#if STADIA_BLE_RECONNECT_FIX
                    g_controller_profile == PROFILE_STADIA_BLE
                        ? "BLE START -> CONNECTABLE ADVERTISING (RAM bond retained; central "
                          "reconnects)\r\n"
                        :
#endif
                        "BT START -> RECONNECT LAST PEER (RAM key retained)\r\n");
        }
#endif
        assistant_event_t gesture = {0};
        uint8_t was_selecting = g_assistant_ui.selecting;
        int brightness_blocks_gesture = 0;
        /* Assistant+Left/Right: previous/next host slot of this identity.
         * Blocked while selecting a profile or in the calibration /
         * power-off chords, like the brightness chord, and by the
         * tournament lock, like profile switching. */
        int host_slot_step_dir = host_slot_chord_step(
            &host_chord, asst_held, left_held, right_held,
            stadia_held || capture_held || was_selecting || poweroff_chord ||
                tournament_locked());
        if (host_slot_step_dir) {
            host_slot_switch(host_slot_step_dir, &has_bt, has_led, i2c_base, lp_addr);
            in = (pro_input_t){.lx = 2048u, .ly = 2048u, .rx = 2048u, .ry = 2048u};
            printed_banner = 0u;
            last_led_state = 0xffu;
            continue;
        }
#if STADIA_ASSISTANT_BRIGHTNESS
        int light_step = assistant_brightness_step(&light_chord, asst_held, stadia_held, up_held,
                                                   down_held, capture_held, x_held, was_selecting,
                                                   &brightness_blocks_gesture);
#endif
        if (host_chord.latched || host_chord.masked_directions)
            brightness_blocks_gesture = 1;
        if (g_ux_timer_ready)
            gesture = assistant_ui_step(
                &g_assistant_ui, loop_now, asst_held, (uint8_t)(act2 & 15u),
                stadia_held || capture_held || brightness_blocks_gesture || tournament_locked(),
                g_controller_profile);
        int reset_event = 0;
        if (g_ux_timer_ready)
            reset_event = pair_reset_chord_step(&reset_chord, loop_now, stadia_held, top_y_held,
                                                asst_held || capture_held || was_selecting ||
                                                    g_assistant_ui.selecting ||
                                                    tournament_locked());
#if !STADIA_ASSISTANT_BRIGHTNESS
        int light_step =
            led_chord_step(&light_chord, stadia_held, up_held, down_held,
                           asst_held || capture_held || x_held || g_assistant_ui.selecting);
#endif
        if (tournament_locked()) {
            light_step = 0;
            g_req_led_level = 0xffu;
        }
        if (light_step || g_req_led_level != 0xffu) {
            if (g_req_led_level != 0xffu) {
                g_led_level = g_req_led_level;
                g_req_led_level = 0xffu;
            } else
                g_led_level = led_adjust(g_led_level, light_step);
#if STADIA_A20
            g_a20_tuning[0] = g_led_level;
            for (unsigned p = 0; p < PROFILE_COUNT; p++)
                g_a20_profile_tuning[p][0] = g_led_level;
#endif
            last_led_state = 0xffu;
            if (g_usb_cfg && g_usb_dtr) {
                usb_cdc_puts("LED=");
                usb_cdc_put_u32(k_led_percent[g_led_level]);
                usb_cdc_puts("%\r\n");
            }
        }
#if !STADIA_A20
        if (asst_held && stadia_held && capture_held) {
            poweroff_hold++;
            if (poweroff_hold >= 30000u) {
                stadia_power_off(has_bt, has_led, i2c_base, lp_addr);
            }
        } else
            poweroff_hold = 0u;
#else
        poweroff_hold = 0u;
#endif

        if (reset_event || g_req_pair_reset) {
            g_req_pair_reset = 0u;
            if (has_bt)
                bt_user_disconnect_or_reset(1);
            last_led_state = 0xffu;
        }
        if (gesture.flags & UX_DISCONNECT) {
            if (has_bt)
                bt_user_disconnect_or_reset(0);
            last_led_state = 0xffu;
        }
        if (gesture.flags & UX_SELECT_ENTER) {
            haptics_stop_all();
            if (g_usb_cfg && g_usb_dtr)
                usb_cdc_puts(
                    STADIA_A15 ? "SELECT: X=Xbox BLE, Y=Switch, B=Stadia Classic, A=Stadia BLE, "
                                 "Right+B=DualSense\r\n"
                    : STADIA_BLE_PROFILE
                        ? "SELECT: physical X=Xbox, Y=Switch, B=Stadia Classic, A=Stadia BLE "
                          "(Guide/15s cancels)\r\n"
                        : "SELECT: physical X=Xbox, Y=Switch, B=Stadia, A=cancel (15s)\r\n");
        }
        if (gesture.flags & UX_SELECT_CANCEL) {
            if (g_ux_timer_ready)
                assistant_ui_show(&g_assistant_ui, loop_now, g_controller_profile);
        }
        if (tournament_locked()) {
            g_req_profile_toggle = 0u;
            g_req_pair_reset = 0u;
            g_hid_profile_req = -1;
        }
        if ((gesture.flags & UX_SELECT_COMMIT) || g_req_profile_toggle ||
            (g_hid_profile_req >= 0 && g_hid_profile_wait == 0)) {
            uint8_t config_profile_request = g_hid_profile_req >= 0;
            uint8_t target = (gesture.flags & UX_SELECT_COMMIT)
                                 ? gesture.profile
                                 : (g_req_profile_toggle ? profile_next(g_controller_profile)
                                                         : (uint8_t)g_hid_profile_req);
            g_hid_profile_req = -1;
#if STADIA_XBOX_BLE
            /* Config requests have already been translated by
             * profile_config_target(). Preserve its Xbox-BLE selector flag.
             * Recomputing from the translated Stadia BLE target would clear
             * the flag and silently apply the wrong identity. */
            if (!config_profile_request) {
                if (STADIA_A15 && !(gesture.flags & UX_SELECT_COMMIT) && g_xbox_ble)
                    target = PROFILE_STADIA;
                g_request_xbox_ble =
                    target == PROFILE_XBOX &&
                    (STADIA_A15 || ((gesture.flags & UX_SELECT_COMMIT) && (act3 & (1u << 3))));
                if (g_request_xbox_ble)
                    target = PROFILE_STADIA_BLE;
                if (STADIA_DS_PC && (gesture.flags & UX_SELECT_COMMIT) &&
                    target == PROFILE_STADIA && (act3 & (1u << 3)))
                    target = PROFILE_DS;
            }
#endif
            g_req_profile_toggle = 0u;
            controller_set_profile(target, &has_bt, has_led, i2c_base, lp_addr);
            in = (pro_input_t){.lx = 2048u, .ly = 2048u, .rx = 2048u, .ry = 2048u};
            printed_banner = 0u;
            last_led_state = 0xffu;
            poweroff_hold = idle_ticks = prev_btn_packed = 0u;
            continue;
        }

#if STADIA_XBOX_A2DP
        a2dp_output_poll();
#endif
        /* Sample one axis pair per loop (RX/RY, LX/LY, triggers): both
         * axes of a stick come from the same pass instead of passes
         * ~83 us apart, and the full set refreshes in three passes. */
        uint32_t ch_idx = (DIAG_STATUS->ticks % 3u) * 2u;
        stick_val[ch_idx] = adc_read_avg(ADC1_BASE, k_stick_channels[ch_idx]);
        stick_val[ch_idx + 1u] = adc_read_avg(ADC1_BASE, k_stick_channels[ch_idx + 1u]);
#if STADIA_A20
        /* 64 fresh readings per axis while the amber LED marks sampling. */
        if (g_stick_calibrating && ch_idx < 4u) {
            for (uint32_t a = ch_idx; a < ch_idx + 2u; ++a) {
                if (calibration_count[a] < 64u) {
                    calibration_sum[a] += stick_val[a];
                    calibration_count[a]++;
                }
            }
            if (calibration_count[0] == 64u && calibration_count[1] == 64u &&
                calibration_count[2] == 64u && calibration_count[3] == 64u) {
                /* Keep the learned center across profile changes and STOP wake.
                 * Range extents were measured from the old centre, so shift
                 * them by the same delta instead of leaving them stale. */
                {
                    uint16_t old_centers[4], new_centers[4];
                    for (unsigned axis = 0; axis < 4; axis++) {
                        old_centers[axis] = idle_sticks[axis];
                        new_centers[axis] = (uint16_t)((calibration_sum[axis] + 32u) / 64u);
                    }
                    a20_range_recenter(&g_stick_range, old_centers, new_centers);
                    for (unsigned axis = 0; axis < 4; axis++)
                        idle_sticks[axis] = g_stick_center_cal[axis] = new_centers[axis];
                }
                g_stick_center_calibrated = 1u;
                g_stick_calibrating = 0u;
                last_led_state = 0xffu;
                /* App-requested calibration saves itself; the on-controller
                 * chord stays RAM-only as before. */
                if (g_cal_autosave) {
                    g_cal_autosave = 0u;
                    int rc = nvm_save_calibration();
                    if (g_usb_cfg && g_usb_dtr)
                        usb_cdc_puts(rc == 0 ? "CALIBRATION: centers saved to flash\r\n"
                                             : "CALIBRATION: flash save failed\r\n");
                } else if (g_usb_cfg && g_usb_dtr)
                    usb_cdc_puts("CALIBRATION: stick centers updated in RAM; no deadzone\r\n");
            }
        }
#endif
        if (has_bt) {
            lpuart3_drain_rx();
        }

        /* Battery-only auto-suspend on idle (VBUS absent: PG_STAT == 0 && !g_usb_cfg):
         * ~3 min disconnected idle or ~10 min connected idle */
        int32_t stick_delta = (int32_t)stick_val[ch_idx] - (int32_t)idle_sticks[ch_idx];
        if (stick_delta < 0)
            stick_delta = -stick_delta;
        int on_battery = (!g_usb_cfg && g_chg_reg08 != 0xFFu && (g_chg_reg08 & 0x04u) == 0u);
        if (!on_battery || (act1 | act2 | act3 | act4) != 0u || stick_delta > 180 ||
            g_rumble_wdog > 0u
#if STADIA_XBOX_A2DP
            || g_audio_running
#endif
        ) {
            idle_ticks = 0u;
        } else {
            idle_ticks++;
            uint32_t idle_limit = g_bt.connected ? 7200000u : 2160000u;
#if STADIA_A20
            idle_limit =
                (uint32_t)g_a20_tuning[(g_bt.connected || g_ble.connected) ? 7 : 6] * 720000u;
#endif
            if (idle_limit && idle_ticks >= idle_limit) {
                stadia_enter_sleep(&has_bt, has_led, i2c_base, lp_addr, idle_sticks, g_sleep_mode);
                for (uint32_t i = 0u; i < 6u; ++i)
                    stick_val[i] = idle_sticks[i];
                last_led_state = 0xFFu;
                printed_banner = 0u;
                idle_ticks = 0u;
                if (has_bt && g_last_peer_valid) {
                    bt_start_reconnect();
                }
                continue;
            }
        }
        if (!STADIA_XBOX_A2DP && g_usb_cfg && g_usb_dtr && ((DIAG_STATUS->ticks & 2047u) == 0u)) {
            usb_cdc_puts("ADC IN8=");
            usb_cdc_put_u32(stick_val[4]);
            usb_cdc_puts(" IN13=");
            usb_cdc_put_u32(stick_val[5]);
            usb_cdc_puts(" LX=");
            usb_cdc_put_u32(stick_val[2]);
            usb_cdc_puts(" LY=");
            usb_cdc_put_u32(stick_val[3]);
            usb_cdc_puts(" RX=");
            usb_cdc_put_u32(stick_val[0]);
            usb_cdc_puts(" RY=");
            usb_cdc_put_u32(stick_val[1]);
            usb_cdc_puts(" BT=");
            usb_cdc_put_u32(g_bt.connected);
            usb_cdc_puts("/");
            usb_cdc_put_u32(g_bt.l2cap_open[0]);
            usb_cdc_puts("/");
            usb_cdc_put_u32(g_bt.hid_ready);
            usb_cdc_puts("\r\n");
        }

        /* Pack Switch Pro Controller inputs (with L2/R2 hysteresis) */
        static uint8_t zr_pressed = 0u;
        static uint8_t zl_pressed = 0u;
        if (!zr_pressed && (stick_val[4] + 350u < idle_sticks[4]))
            zr_pressed = 1u;
        else if (zr_pressed && (stick_val[4] + 250u >= idle_sticks[4]))
            zr_pressed = 0u;
        if (!zl_pressed && (stick_val[5] + 350u < idle_sticks[5]))
            zl_pressed = 1u;
        else if (zl_pressed && (stick_val[5] + 250u >= idle_sticks[5]))
            zl_pressed = 0u;

        uint32_t face_gpio = reset_chord.active ? (act2 & ~(1u << 3)) : act2;
        in.btn_right = profile_face_buttons(face_gpio, g_controller_profile);
        if (act4 & (1u << 1))
            in.btn_right |= (1u << 6); /* R (R1) */
        if (zr_pressed)
            in.btn_right |= (1u << 7); /* ZR (R2) */

        in.btn_shared = profile_menu_buttons(act2); /* Left Select/Minus, right Start/Plus */
#if STADIA_START_RECONNECT
        if (start_reconnect.consume)
            in.btn_shared &= (uint8_t)~2u;
#endif
        if (act1 & (1u << 2))
            in.btn_shared |= (1u << 2); /* R3 */
        if (act1 & (1u << 0))
            in.btn_shared |= (1u << 3); /* L3 */
        if (act2 & (1u << 11) && !asst_held &&
            (STADIA_ASSISTANT_BRIGHTNESS || !light_chord.guide_latched) && !reset_chord.active)
            in.btn_shared |= (1u << 4); /* Home */
        if (act2 & (1u << 15) && !(asst_held && stadia_held))
            in.btn_shared |= (1u << 5); /* Capture */
        /* Assistant UX consumes its gestures before optional A20 remapping. */

        in.btn_left = 0u;
        if (act3 & (1u << 1))
            in.btn_left |= (1u << 0); /* Down */
        if (act3 & (1u << 0))
            in.btn_left |= (1u << 1); /* Up */
        if (act3 & (1u << 3))
            in.btn_left |= (1u << 2); /* Right */
        if (act3 & (1u << 2))
            in.btn_left |= (1u << 3); /* Left */
        in.btn_left &= (uint8_t)~(light_chord.masked_directions | host_chord.masked_directions);
        if (act4 & (1u << 0))
            in.btn_left |= (1u << 6); /* L (L1) */
        if (zl_pressed)
            in.btn_left |= (1u << 7); /* ZL (L2) */

        /* Center 12-bit stick values around idle_sticks */
        int32_t stick_d[4];
        for (unsigned axis = 0u; axis < 4u; ++axis) {
            stick_d[axis] = (int32_t)stick_val[axis] - (int32_t)idle_sticks[axis];
#if STADIA_A20
            a20_range_capture_sample(&g_range_capture, axis, stick_d[axis]);
            stick_d[axis] = a20_range_scale(&g_stick_range, axis, stick_d[axis], XBOX_STICK_SPAN);
#endif
        }
        int32_t rx_s = 2048 + stick_d[0];
        int32_t ry_s = 2048 + stick_d[1];
        int32_t lx_s = 2048 + stick_d[2];
        int32_t ly_s = 2048 + stick_d[3];
        in.rx = (uint16_t)(rx_s < 0 ? 0 : (rx_s > 4095 ? 4095 : rx_s));
        in.ry = (uint16_t)(ry_s < 0 ? 0 : (ry_s > 4095 ? 4095 : ry_s));
        in.lx = (uint16_t)(lx_s < 0 ? 0 : (lx_s > 4095 ? 4095 : lx_s));
        in.ly = (uint16_t)(ly_s < 0 ? 0 : (ly_s > 4095 ? 4095 : ly_s));
#if STADIA_A20
        if (g_stick_calibrating)
            in = (pro_input_t){.lx = 2048u, .ly = 2048u, .rx = 2048u, .ry = 2048u};
#endif
        in.lt = profile_trigger(stick_val[5], idle_sticks[5]);
        in.rt = profile_trigger(stick_val[4], idle_sticks[4]);
#if STADIA_A20
        if (asst_held && !stadia_held && !capture_held && !g_assistant_ui.selecting)
            in.btn_shared |= 64u;
        pro_input_t physical = in; /* macro trigger/cancel see raw input */
        a20_remap(&in, g_controller_profile);
        /* Switch reports have no Assistant button; do not set reserved bits. */
        if (g_controller_profile == PROFILE_SWITCH)
            in.btn_shared &= (uint8_t)~64u;
        {
            static a20_socd_t socd_state;
            a20_socd(&in, &socd_state);
        }
        a20_sticks(&in, XBOX_STICK_SPAN);
        in.lt = a20_trigger_ex(in.lt, g_a20_tuning[A20_K_TRIG_LO], g_a20_tuning[A20_K_TRIG_HI],
                               g_a20_tuning[A20_K_LT_EXPONENT]);
        in.rt = a20_trigger_ex(in.rt, g_a20_tuning[A20_K_R_TRIG_LO],
                               g_a20_tuning[A20_K_R_TRIG_HI], g_a20_tuning[A20_K_RT_EXPONENT]);
        /* Digital LT/RT from the processed analog value and the player's
         * per-trigger press point; this replaces the fixed raw-count
         * hysteresis above. A hair trigger snaps the analog value to the
         * same press and release points. */
        {
            static uint8_t lt_digital, rt_digital;
            if (g_a20_tuning[A20_K_TRIG_HAIR] & 1u)
                in.lt = a20_hair_trigger(in.lt, g_a20_tuning[A20_K_TRIG_DIGITAL], &lt_digital);
            else
                lt_digital = a20_trigger_digital(in.lt, lt_digital);
            if (g_a20_tuning[A20_K_TRIG_HAIR] & 2u)
                in.rt =
                    a20_hair_trigger(in.rt, g_a20_tuning[A20_K_R_TRIG_DIGITAL], &rt_digital);
            else
                rt_digital = a20_trigger_digital_ex(in.rt, rt_digital,
                                                    g_a20_tuning[A20_K_R_TRIG_DIGITAL]);
            in.btn_left = (uint8_t)((in.btn_left & 0x7fu) | (lt_digital ? 0x80u : 0u));
            in.btn_right = (uint8_t)((in.btn_right & 0x7fu) | (rt_digital ? 0x80u : 0u));
        }
        /* Turbo is a macro-class feature: the tournament lock disables
         * it, and macro_apply's locked argument cancels a running macro
         * and refuses new starts. macro_apply still runs while locked
         * so that cancellation (and the macro LED) actually happens. */
        if (g_ux_timer_ready) {
            if (!tournament_locked())
                a20_turbo(&in, loop_now, g_controller_profile);
            g_macro_led = (uint8_t)macro_apply(
                &g_macro_state, g_macro_slots, &physical, &in, loop_now,
                g_controller_profile == PROFILE_SWITCH,
                macro_locked() || g_stick_calibrating || g_assistant_ui.selecting ||
                    g_assistant_ui.consume_inputs);
        }
#endif
        if (g_assistant_ui.selecting || g_assistant_ui.consume_inputs)
            in = (pro_input_t){.lx = 2048u, .ly = 2048u, .rx = 2048u, .ry = 2048u};
        usb_xbox_update(&in);

        uint32_t btn_packed =
            (uint32_t)in.btn_right | ((uint32_t)in.btn_shared << 8) | ((uint32_t)in.btn_left << 16);
        /* Input fingerprint for change detection (axes at >>2, see
         * wireless_input_signature in report_pacer.h). */
        uint8_t in_sig[WIRELESS_SIGNATURE_SIZE];
        wireless_input_signature(&in, in_sig);
        uint32_t report_now = g_ux_timer_ready ? loop_now : DIAG_STATUS->ticks * 83u;
#if STADIA_BLE_PROFILE
        if (has_bt && g_controller_profile == PROFILE_STADIA_BLE) {
            ble_poll();
            g_bt.hid_ready = g_ble.connected && g_ble.encrypted && g_ble.cccd_input == 1;
            if (!g_bt.hid_ready)
                report_pacer_reset(&g_report_pacer);
            /* While a USB host is taking our input, stay off the radio: the
             * game must not see the same controller twice. */
            /* Cap BLE input at 2 ACL packets in flight: deeper queues only
             * deliver stale reports late (the controller has up to 8). */
            if (!g_wired_input && g_bt.acl_in_flight < g_acl_limit &&
                g_bt.acl_in_flight < 2u &&
                report_pacer_due(&g_report_pacer, report_now, in_sig, sizeof(in_sig),
                                 REPORT_BLE_MIN_US, REPORT_BLE_KEEPALIVE_US)) {
                ble_input(&in);
                report_pacer_sent(&g_report_pacer, report_now, in_sig, sizeof(in_sig));
            }
        } else
#endif
            if (has_bt && g_bt.hid_ready && !g_wired_input) {
            if (g_bt.report_mode == 0x30u || g_controller_profile != PROFILE_SWITCH) {
                /* Switch full mode is a fixed 15 ms stream like a real Pro
                 * Controller; other identities report on change. */
                int sw = g_controller_profile == PROFILE_SWITCH;
                if (g_bt.l2cap_open[2] && g_bt.acl_in_flight < 4u &&
                    report_pacer_due(&g_report_pacer, report_now, in_sig, sizeof(in_sig),
                                     sw ? REPORT_SWITCH_US : REPORT_CLASSIC_MIN_US,
                                     sw ? REPORT_SWITCH_US : REPORT_KEEPALIVE_US)) {
                    hid_send_input_report(&in);
                    report_pacer_sent(&g_report_pacer, report_now, in_sig, sizeof(in_sig));
                }
            } else {
                /* 0x3F simple mode: emit on any input change. Comparing only
                 * buttons froze the sticks/triggers until a button moved;
                 * the signature covers axes/triggers at >>2, so idle noise
                 * in one bucket still sends nothing. */
                if (!prev_in_sig_valid || wireless_signature_changed(in_sig, prev_in_sig)) {
                    if (g_bt.l2cap_open[2] && g_bt.acl_in_flight < 4u) {
                        hid_send_input_report(&in);
                        for (unsigned i = 0u; i < sizeof(in_sig); ++i)
                            prev_in_sig[i] = in_sig[i];
                        prev_in_sig_valid = 1u;
                    } /* else keep prev: retry once the ACL queue drains */
                }
            }
        } else {
            report_pacer_reset(&g_report_pacer);
            prev_in_sig_valid = 0u;
        }
        prev_btn_packed = btn_packed;

        if (has_led) {
            /* Blink phase from a deadline on the pass snapshot: the loop
             * cadence varies with USB/BT service, which is what made the
             * pairing blink look irregular when it counted passes. */
            uint32_t now_us = g_ux_timer_ready ? loop_now : (DIAG_STATUS->ticks * 83u);
            uint8_t on = led_phase(&led_blink, now_us,
                                   g_bt.reconn_state == 1u ? 150000u : 600000u);
            uint32_t st;
            if (g_macro_led) {
                st = ((now_us / 150000u) & 1u) ? 7u : 0u; /* macro playing */
            } else if (g_wired_input) {
                st = 4u; /* USB input active: steady LED, never a pairing blink */
            } else {
                st = (g_bt.hid_ready || (g_controller_profile == PROFILE_XBOX && g_usb_cfg))
                         ? 4u
                         : (g_bt.l2cap_open[0]
                                ? 3u
                                : (g_bt.connected ? 2u
                                                  : (has_bt ? (on ? 1u : 0u) : (on ? 5u : 6u))));
            }
            if (st != last_led_state) {
                last_led_state = st;
                if (st == 4u) {
                    /* Solid Orange + White when HID Interrupt is ready (LP5562 ch G = Orange LED on Stadia PCB) */
                    lp5562_set_logical(0x00u, g_controller_profile == PROFILE_XBOX ? 0u : 0x80u,
                                       0x00u, g_controller_profile == PROFILE_STADIA ? 0u : 0xFFu);
                } else if (st == 3u) {
                    /* Solid Orange when SDP channel is open */
                    lp5562_set_logical(0x00u, 0xFFu, 0x00u, 0x00u);
                } else if (st == 2u) {
                    lp5562_set_logical(0x00u, 0x00u, 0x00u, 0xFFu); /* ACL connected */
                } else if (st == 1u) {
                    lp5562_set_logical(0x00u, 0x00u, 0x00u, 0xFFu);
                } else if (st == 0u) {
                    lp5562_set_logical(0x00u, 0x00u, 0x00u, 0x00u);
                } else if (st == 7u) {
                    lp5562_set_logical(0xFFu, 0x00u, 0xFFu, 0x00u); /* macro */
                } else if (st == 5u) {
                    lp5562_set_logical(0xFFu, 0x00u, 0x00u, 0x00u);
                } else {
                    lp5562_set_logical(0x00u, 0xFFu, 0x00u, 0x00u);
                }
            }
            lp5562_render(i2c_base, lp_addr, now_us, 0);
        }
#if STADIA_STARTUP_WATCHDOG_MODEL
        if (g_ux_timer_ready)
            watchdog_model_poll(loop_now);
#endif
        delay_cycles(5000u);
    }
}

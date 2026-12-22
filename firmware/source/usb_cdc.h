#pragma once
#include <stdint.h>
#include <stddef.h>
#include "controller_profile.h"
#include "host_log.h"
#include "usb_profile_desc.h"
#if STADIA_A16
#include "usb_wired.h"
static uint8_t wired_alt, wired_set_len, wired_set_id, wired_idle;
static uint32_t wired_packets, wired_drops;
static void wired_pcm(const uint8_t *, unsigned);
#endif

/* i.MX RT1060 USB1 (ChipIdea EHCI Device) & USBPHY1 */
#ifdef STADIA_USB_HOST_TEST
#if defined(__arm__) || defined(__thumb__)
#error STADIA_USB_HOST_TEST must never be enabled for a device firmware build
#endif
extern volatile uint32_t g_usb_test_regs[128];
extern volatile uint32_t g_usb_test_phy[64];
#define USB1_BASE ((uintptr_t)g_usb_test_regs)
#define USBPHY1_BASE ((uintptr_t)g_usb_test_phy)
#else
#define USB1_BASE 0x402E0000u
#define USBPHY1_BASE 0x400D9000u
#endif

#define USB_USBCMD (*(volatile uint32_t *)(USB1_BASE + 0x140u))
#define USB_USBSTS (*(volatile uint32_t *)(USB1_BASE + 0x144u))
#define USB_FRINDEX (*(volatile uint32_t *)(USB1_BASE + 0x14Cu))
#define USB_DEVICEADDR (*(volatile uint32_t *)(USB1_BASE + 0x154u))
#define USB_EPLISTADDR (*(volatile uint32_t *)(USB1_BASE + 0x158u))
#define USB_PORTSC1 (*(volatile uint32_t *)(USB1_BASE + 0x184u))
#define USB_USBMODE (*(volatile uint32_t *)(USB1_BASE + 0x1A8u))
#define USB_EPSETUPSR (*(volatile uint32_t *)(USB1_BASE + 0x1ACu))
#define USB_EPPRIME (*(volatile uint32_t *)(USB1_BASE + 0x1B0u))
#define USB_EPFLUSH (*(volatile uint32_t *)(USB1_BASE + 0x1B4u))
#define USB_EPSTAT (*(volatile uint32_t *)(USB1_BASE + 0x1B8u))
#define USB_EPCOMPLETE (*(volatile uint32_t *)(USB1_BASE + 0x1BCu))
#define USB_EPCTRL(n) (*(volatile uint32_t *)(USB1_BASE + 0x1C0u + ((uint32_t)(n) * 4u)))

#define USBPHY_PWD (*(volatile uint32_t *)(USBPHY1_BASE + 0x00u))
#define USBPHY_CTRL (*(volatile uint32_t *)(USBPHY1_BASE + 0x30u))
#define USBPHY_CTRL_SET (*(volatile uint32_t *)(USBPHY1_BASE + 0x34u))
#define USBPHY_CTRL_CLR (*(volatile uint32_t *)(USBPHY1_BASE + 0x38u))

static inline void usb_dsb(void) {
#ifndef STADIA_USB_HOST_TEST
    __asm__ volatile("dsb sy" ::: "memory");
#endif
}

/* ChipIdea Queue Head (64 bytes) & Transfer Descriptor (32 bytes) in OCRAM (0x20200000) */
typedef struct __attribute__((packed, aligned(64))) {
    volatile uint32_t cap;
    volatile uint32_t curr_dtd;
    volatile uint32_t next_dtd;
    volatile uint32_t token;
    volatile uint32_t buf[5];
    volatile uint32_t reserved;
    volatile uint32_t setup[2];
    volatile uint32_t pad[4];
} usb_qhd_t;

typedef struct __attribute__((packed, aligned(32))) {
    volatile uint32_t next;
    volatile uint32_t token;
    volatile uint32_t buf[5];
    volatile uint32_t pad;
} usb_dtd_t;

/* OCRAM DMA workspace @ 0x20200000 (2048-byte aligned for ENDPOINTLISTADDR) */
typedef struct {
#if STADIA_A16
    /* 12 queue heads: EPn OUT = 2n, IN = 2n+1, so EP5 IN is index 11.
     * The old 10-entry array ended at EP4 IN (9) and the EP5 setup wrote
     * qhd[9], leaving the hardware reading a queue head past the array. */
    usb_qhd_t qhd[12];
    usb_dtd_t dtd[12];
    uint8_t ep0_buf[256], iso[384];
#else
    usb_qhd_t
        qhd[8]; /* EP0 OUT, EP0 IN, EP1 OUT, EP1 IN, EP2 OUT, EP2 IN, EP3 OUT, EP3 IN (512B) */
    usb_dtd_t dtd[8]; /* One dTD per endpoint direction (256B) */
    uint8_t ep0_buf[128];
#endif
    uint8_t bulk_rx[512];
    uint8_t bulk_tx[512];
    uint8_t line_coding[7];
#if STADIA_A16
    uint8_t xbox_rx[64], xbox_tx[64];
    /* 65, not 64: the config feature report arrives as report ID plus
     * 64 payload bytes, and posting a 65-byte EP0 OUT transfer into a
     * 64-byte buffer wrote one byte past the DMA workspace. */
    uint8_t ctrl_rx[65];
#else
    uint8_t xbox_rx[32];
    uint8_t xbox_tx[32];
#endif
} usb_ocram_t;

#if STADIA_A16
_Static_assert(sizeof(usb_ocram_t) <= 4096, "USB overlaps audio");
#else
_Static_assert(sizeof(usb_ocram_t) <= 2048u, "USB DMA workspace must fit its reserved 2 KiB");
#endif
#ifdef STADIA_USB_HOST_TEST
extern usb_ocram_t g_usb_test_ocram;
#define USB_OCRAM (&g_usb_test_ocram)
#else
#define USB_OCRAM ((usb_ocram_t *)0x20200000u)
#endif

static volatile uint8_t g_usb_cfg = 0u;
static volatile uint8_t g_usb_dtr = 0u;
static uint8_t g_cdc_rx_ring[256];
static volatile uint32_t g_cdc_rx_head = 0u;
static volatile uint32_t g_cdc_rx_tail = 0u;
#if STADIA_A16
/* NOLOAD scratch; ring indices reset before either endpoint can access it. */
static uint8_t g_cdc_tx_ring[1024] __attribute__((section(".audio_buffers.cdc")));
#else
static uint8_t g_cdc_tx_ring[1024];
#endif
static uint32_t g_cdc_tx_head = 0u;
static uint32_t g_cdc_tx_tail = 0u;
static uint8_t g_cdc_tx_zlp = 0u;
static uint16_t g_usb_bulk_mps = 64u;
static uint8_t g_usb_xbox_latest[20];
static uint8_t g_usb_xbox_valid = 0u;
static uint16_t g_usb_xbox_frame = 0u;

static int usb_high_speed(void) {
    return ((USB_PORTSC1 >> 26) & 3u) == 2u;
}

/* True while a USB host is applying VBUS and the device is attached.  Used to
 * tell a cable-powered session (no Bluetooth, steady LED, power off on unplug)
 * apart from a battery session that merely happens to be charging. */
static int usb_host_present(void) {
    return (USB_PORTSC1 & 1u) != 0u;
}

static const uint8_t k_str0[4] = {4u, 0x03u, 0x09u, 0x04u};
static const uint8_t k_str1[14] = {14u, 0x03u, 'S', 0, 't', 0, 'a', 0, 'd', 0, 'i', 0, 'a', 0};
static const uint8_t k_str2[22] = {22u, 0x03u, 'S', 0,   't', 0,   'a', 0,   'd', 0,   'i',
                                   0,   'a',   0,   ' ', 0,   'C', 0,   'D', 0,   'C', 0};
static const uint8_t k_str3[10] = {10u, 0x03u, '0', 0, '0', 0, '0', 0, '1', 0};
static const uint8_t k_str_xbox[24] = {24u, 3u, 'S', 0, 't', 0, 'a', 0, 'd', 0, 'i', 0,
                                       'a', 0,  ' ', 0, 'X', 0, 'b', 0, 'o', 0, 'x', 0};

/* Factory Bluetooth address (HCI order, LSB first), filled from NVM or the
 * first radio boot. Declared here so the USB serial can use it. */
static uint8_t g_factory_bt_addr[6];
static uint8_t g_factory_bt_addr_valid = 0u;

/* Unique USB serial from the factory BT MAC: 12 hex digits in display
 * order plus one suffix character keeping the per-profile/layout Windows
 * instance separation the old "A16x" serials provided. Returns the string
 * descriptor length, or 0 when the address is not known yet (caller falls
 * back to the legacy serial for that enumeration). */
static unsigned usb_serial_string(uint8_t *b, char suffix) {
    static const char hx[] = "0123456789ABCDEF";
    uint8_t any = 0u;
    for (unsigned i = 0u; i < 6u; ++i)
        any |= g_factory_bt_addr[i];
    if (!g_factory_bt_addr_valid || !any)
        return 0u;
    unsigned n = 2u;
    for (unsigned i = 0u; i < 6u; ++i) {
        uint8_t v = g_factory_bt_addr[5u - i];
        b[n++] = (uint8_t)hx[v >> 4];
        b[n++] = 0u;
        b[n++] = (uint8_t)hx[v & 15u];
        b[n++] = 0u;
    }
    b[n++] = (uint8_t)suffix;
    b[n++] = 0u;
    b[0] = (uint8_t)n;
    b[1] = 3u;
    return n;
}

static void usb_start_dtd(uint32_t idx, const void *buf, uint32_t len) {
    usb_dtd_t *d = &USB_OCRAM->dtd[idx];
    usb_qhd_t *q = &USB_OCRAM->qhd[idx];
    uint32_t addr = (uint32_t)buf;
    d->next = 1u;                                    /* Terminate */
    d->token = (len << 16) | (1u << 15) | (1u << 7); /* IOC | Active */
    d->buf[0] = addr;
    d->buf[1] = (addr + 0x1000u) & ~0xFFFu;
    d->buf[2] = 0u;
    d->buf[3] = 0u;
    d->buf[4] = 0u;
    q->next_dtd = (uint32_t)d;
    q->token &= ~0xFFu;
    usb_dsb();
    uint32_t ep = idx >> 1;
    uint32_t dir = idx & 1u;
    USB_EPPRIME = 1u << (ep + (dir ? 16u : 0u));
}

static void usb_ep0_tx(const void *src, uint32_t len, uint32_t wlength) {
    if (len > wlength) {
        len = wlength;
    }
    if (len > sizeof(USB_OCRAM->ep0_buf)) {
        len = sizeof(USB_OCRAM->ep0_buf);
    }
    const uint8_t *s = (const uint8_t *)src;
    for (uint32_t i = 0u; i < len; ++i) {
        USB_OCRAM->ep0_buf[i] = s[i];
    }
    usb_start_dtd(1u, USB_OCRAM->ep0_buf, len);
    if (len > 0u) {
        usb_start_dtd(0u, USB_OCRAM->ep0_buf, 0u); /* Status OUT */
    }
}

static void usb_ep0_ack(void) {
    usb_start_dtd(1u, USB_OCRAM->ep0_buf, 0u);
}
#if STADIA_A16
static int wired_flush_audio(void) {
    USB_EPFLUSH = 1u << 4;
#ifdef STADIA_USB_HOST_TEST
    USB_EPFLUSH = 0;
#endif
    for (unsigned i = 0; i < 200000; i++)
        if (!(USB_EPFLUSH & (1u << 4)))
            return 1;
    USB_EPCTRL(0) |= 0x10001;
    return 0;
}
#endif

static void usb_cdc_init(void) {
    g_usb_layout_no_cdc = (uint8_t)(STADIA_PRODUCTION_NO_CDC && !(g_options & STADIA_OPT_DEBUG));
#if STADIA_A16
    wired_alt = wired_set_len = wired_sw_mode = wired_sw_led = wired_seq = 0;
    g_player_index = 0;
    wired_reply_clear();
    wired_sw_enabled = 1; /* USB hosts may send 0x10 without a prior 0x48. */
#endif
    g_usb_cfg = 0u;
    g_usb_dtr = 0u;
    g_cdc_rx_head = 0u;
    g_cdc_rx_tail = 0u;
    g_cdc_tx_head = 0u;
    g_cdc_tx_tail = 0u;
    g_cdc_tx_zlp = 0u;
    g_usb_xbox_valid = 0u;
    g_usb_xbox_frame = 0u;
    g_usb_bulk_mps = 64u;

    /* Wake USBPHY1 cleanly (IMXRT1060RM: MUST clear SFTRST and CLKGATE in separate writes) */
    USBPHY_CTRL_CLR = (1u << 31); /* Step 1: clear SFTRST ONLY */
    usb_dsb();
    USBPHY_CTRL_CLR = (1u << 30); /* Step 2: clear CLKGATE ONLY */
    usb_dsb();
    USBPHY_PWD = 0u;                           /* Step 3: power up all analog PHY blocks */
    USBPHY_CTRL_SET = (1u << 15) | (1u << 14); /* ENUTMILEVEL3 | ENUTMILEVEL2 */
    for (volatile uint32_t d = 0u; d < 500000u; ++d) {
    }

    /* Disconnect and reset USB1 controller cleanly */
    USB_PORTSC1 &= ~(1u << 23); /* Ensure PHCD is clear */
    USB_USBCMD &= ~1u;
    for (volatile uint32_t d = 0u; d < 2000000u; ++d) {
    }
    USB_USBCMD |= (1u << 1);
    for (uint32_t t = 0u; t < 2000000u && (USB_USBCMD & (1u << 1)); ++t) {
    }

    USBPHY_PWD = 0u;
    USB_USBMODE = 0x02u | (1u << 3); /* Device mode + SLOM */

    uint8_t *p = (uint8_t *)USB_OCRAM;
    for (uint32_t i = 0u; i < sizeof(usb_ocram_t); ++i) {
        p[i] = 0u;
    }
    /* Default 115200 8N1 line coding */
    USB_OCRAM->line_coding[0] = 0x00u;
    USB_OCRAM->line_coding[1] = 0xC2u;
    USB_OCRAM->line_coding[2] = 0x01u;
    USB_OCRAM->line_coding[3] = 0x00u;
    USB_OCRAM->line_coding[6] = 8u;

    /* EP0 OUT (idx 0) and EP0 IN (idx 1): MPS=64, IOS=1 */
    USB_OCRAM->qhd[0].cap = (64u << 16) | (1u << 15);
    USB_OCRAM->qhd[0].next_dtd = 1u;
    USB_OCRAM->qhd[1].cap = (64u << 16) | (1u << 15);
    USB_OCRAM->qhd[1].next_dtd = 1u;
    /* EP1 IN (idx 3): Interrupt MPS=16 */
    USB_OCRAM->qhd[3].cap = (16u << 16);
    USB_OCRAM->qhd[3].next_dtd = 1u;
    /* EP2 OUT (idx 4) & EP2 IN (idx 5): Bulk MPS=64, ZLT=1 */
    USB_OCRAM->qhd[4].cap = (64u << 16) | (1u << 29);
    USB_OCRAM->qhd[4].next_dtd = 1u;
    USB_OCRAM->qhd[5].cap = (64u << 16) | (1u << 29);
    USB_OCRAM->qhd[5].next_dtd = 1u;
    /* EP3 OUT/IN are reserved for XUSB and enabled only in Xbox profile. */
    USB_OCRAM->qhd[6].cap = (32u << 16) | (1u << 29);
    USB_OCRAM->qhd[6].next_dtd = 1u;
    USB_OCRAM->qhd[7].cap = (32u << 16) | (1u << 29);
    USB_OCRAM->qhd[7].next_dtd = 1u;

    usb_dsb();
    USB_EPLISTADDR = (uint32_t)USB_OCRAM->qhd;
    USB_USBSTS = 0xFFFFFFFFu;
    USB_USBCMD = 1u; /* Run / Attach */
}

#if STADIA_A16
/* Stall EP0, recording the refusal when it was addressed to the gamepad
 * interface. Those stalls used to be a blind spot: a host whose
 * SET_REPORT/GET_REPORT we refuse (wrong length, undeclared report)
 * looked exactly like a host that never sent anything. The record is
 * the setup packet fields: bmRequestType, bRequest, wValue, wIndex,
 * wLength, little-endian. */
static void usb_ep0_stall_gamepad(uint8_t bmReq, uint8_t bReq, uint16_t wVal, uint16_t wIndex,
                                  uint16_t wLen) {
    if (!wired_xbox() && wIndex == wired_hid_ifnum()) {
        uint8_t pkt[8] = {bmReq,        bReq,          (uint8_t)wVal,   (uint8_t)(wVal >> 8),
                          (uint8_t)wIndex, (uint8_t)(wIndex >> 8), (uint8_t)wLen,
                          (uint8_t)(wLen >> 8)};
        host_log_add(HOST_LOG_USB_EP0, g_controller_profile, HOST_LOG_REJECTED, pkt, sizeof(pkt));
        wired_bad++;
    }
    USB_EPCTRL(0) |= 0x10001;
}
#endif
static void usb_handle_setup(void) {
    uint32_t s0, s1;
    do {
        USB_USBCMD |= (1u << 13); /* SUTW */
        s0 = USB_OCRAM->qhd[0].setup[0];
        s1 = USB_OCRAM->qhd[0].setup[1];
    } while ((USB_USBCMD & (1u << 13)) == 0u);
    USB_USBCMD &= ~(1u << 13);
    USB_EPSETUPSR = 1u;
    USB_EPCTRL(0) &= ~0x10001u; /* a SETUP packet clears EP0 stall */

    uint8_t bmReq = (uint8_t)(s0 & 0xFFu);
    uint8_t bReq = (uint8_t)((s0 >> 8) & 0xFFu);
    uint16_t wVal = (uint16_t)(s0 >> 16);
    uint16_t wIndex = (uint16_t)s1;
    uint16_t wLen = (uint16_t)(s1 >> 16);
#if STADIA_A16
    wired_set_len = 0;
    uint8_t *b = USB_OCRAM->ep0_buf;
    if (bmReq == 0x80 && bReq == 6) {
        unsigned dt = wVal >> 8;
        if (dt == 1) {
            for (unsigned i = 0; i < 18; i++)
                b[i] = k_xbox_dev_desc[i];
            if (!wired_xbox()) {
                profile_put16(b + 8, profile_vendor(g_controller_profile));
                profile_put16(b + 10, profile_product(g_controller_profile));
            }
            if (usb_no_cdc() && !wired_channels()) {
                b[4] = 0u;
                b[5] = 0u;
                b[6] = 0u;
            } /* no IAD without audio */
            if (wired_xbox())
                profile_put16(b + 10, STADIA_XUSB_PID);
            profile_put16(b + 12, 0x316);
            usb_ep0_tx(b, 18, wLen);
            return;
        }
        /* Microsoft OS 1.0 string: announces the vendor code Windows uses to
         * ask for the XUSB10 compatible ID (see usb_xusb_compat below). */
        if (dt == 3 && (wVal & 255) == 0xEEu && wired_xbox()) {
            static const uint8_t os[18] = {18,
                                           3,
                                           'M',
                                           0,
                                           'S',
                                           0,
                                           'F',
                                           0,
                                           'T',
                                           0,
                                           '1',
                                           0,
                                           '0',
                                           0,
                                           '0',
                                           0,
                                           STADIA_MSOS_VENDOR_CODE,
                                           0};
            usb_ep0_tx(os, 18, wLen);
            return;
        }
        if (dt == 2 || dt == 7) {
            unsigned n = wired_config(b, sizeof(USB_OCRAM->ep0_buf), usb_high_speed(), dt == 7);
            usb_ep0_tx(b, n, wLen);
            return;
        }
        /* Switch profile strings stay honest (manufacturer "Stadia",
         * product "Pro Controller"). Renaming them to Nintendo /
         * "Switch Pro Controller" plus bcdDevice 0x0200 was tried in
         * #31/#32 to match the SDL joystick GUID of a genuine pad
         * (crc fb56): verified on hardware, Steam still sent only the
         * HOME LED subcommand and no rumble, exactly as before. SDL
         * and Steam Input classify the controller by VID/PID alone
         * (057e:2009 -> Switch Pro in controller_type.h GuessControllerType
         * and in SDL_hidapi_switch IsSupportedDevice, which checks the
         * gamepad type derived from VID/PID, never the strings), and
         * SDL's rumble capability comes from the device-info type byte
         * (0x03 Pro), which we already answer. The strings only feed
         * the GUID CRC, which does not gate rumble, so there is no
         * reason to impersonate Nintendo in them. */
        if (dt == 3 && ((wVal & 255) == 2 || (wVal & 255) == 3)) {
            const char *s = (wVal & 255) == 2
                                ? (wired_xbox() ? "Xbox 360 Controller" : controller_profile_name())
                            : wired_xbox()                               ? "A16X"
                            : g_controller_profile == PROFILE_STADIA_BLE ? "A16B"
                            : g_controller_profile == PROFILE_STADIA     ? "A16C"
                            : g_controller_profile == PROFILE_SWITCH     ? "A16N"
                                                                         : "A16D";
#if STADIA_A17
            if (!wired_xbox() && (g_controller_profile == PROFILE_STADIA ||
                                  g_controller_profile == PROFILE_STADIA_BLE))
                s = (wVal & 255) == 2 ? "Stadia BLE"
                                      : "A16B"; /* reuse enumerated Windows instance */
#endif
            if (usb_no_cdc() && (wVal & 255) == 3)
                s = "A16P"; /* new identity: interfaces moved after CDC removal */
            if (!usb_no_cdc() && STADIA_PRODUCTION_NO_CDC && (wVal & 255) == 3)
                s = "A16G"; /* debug mode: own Windows instance */
            if ((wVal & 255) == 3) {
                /* Unique per-device serial; s[3] is the profile/layout
                 * suffix letter of the legacy "A16x" serial. */
                unsigned sn = usb_serial_string(b, s[3]);
                if (sn) {
                    usb_ep0_tx(b, sn, wLen);
                    return;
                }
            }
            unsigned n = 2;
            while (*s && n < 250) {
                b[n++] = *s++;
                b[n++] = 0;
            }
            b[0] = n;
            b[1] = 3;
            usb_ep0_tx(b, n, wLen);
            return;
        }
    }
    /* Extended Compat ID (MS-XUSBI): binds xusb22 to the gamepad interface
     * only. With a non-retail PID Windows enumerates the composite device, so
     * the vendor configuration HID interface stays visible to the apps. */
    if ((bmReq == 0xC0u || bmReq == 0xC1u) && bReq == STADIA_MSOS_VENDOR_CODE) {
        if (wired_xbox() && wIndex == 4u) {
            unsigned n = usb_xusb_compat(b, wired_hid_ifnum());
            usb_ep0_tx(b, n, wLen);
        } else
            USB_EPCTRL(0) |= 0x10001;
        return;
    }
    if (!wired_xbox() && wIndex == wired_hid_ifnum()) {
        if (bmReq == 0x81 && bReq == 6 && wVal == 0x2200) {
            unsigned n;
            const uint8_t *m = wired_map(&n);
            usb_ep0_tx(m, n, wLen);
            return;
        }
        if (bmReq == 0x81 && bReq == 6 && wVal == 0x2100) {
            wired_hid_desc(b);
            usb_ep0_tx(b, 9, wLen);
            return;
        }
        if (bmReq == 0xa1 && bReq == 1) {
            unsigned n = 0;
            if ((wVal >> 8) == 1 && (wVal & 255) == 0x81 &&
                g_controller_profile == PROFILE_SWITCH) {
                /* Declared input report: serve the identify reply on
                 * EP0 too, not only after an 0x80 output report. */
                wired_switch_identify(b);
                n = 64;
            } else if ((wVal >> 8) == 1) {
                n = wired_input(b);
                if (b[0] != (wVal & 255))
                    n = 0;
            } else if ((wVal >> 8) == 3 && g_controller_profile == PROFILE_DS) {
                uint8_t ext = ds_fb.extended;
                n = ds_feature(wVal, g_bt.bd_addr, b);
                ds_fb.extended = ext;
                if (n)
                    for (unsigned i = n - 4; i < n; i++)
                        b[i] = 0;
            }
            if (n)
                usb_ep0_tx(b, n, wLen);
            else
                usb_ep0_stall_gamepad(bmReq, bReq, wVal, wIndex, wLen);
            return;
        }
        if (bmReq == 0x21 && bReq == 9 && ((wVal >> 8) == 2 || (wVal >> 8) == 3) && wLen &&
            wLen <= 64) {
            wired_set_len = wLen;
            wired_set_id = (uint8_t)wVal; /* wValue high byte is report type, low byte is ID */
            usb_start_dtd(0, USB_OCRAM->ctrl_rx, wLen);
            return;
        }
        if (bmReq == 0x21 && bReq == 10) {
            wired_idle = wVal >> 8;
            usb_ep0_ack();
            return;
        }
        if (bmReq == 0xa1 && bReq == 2) {
            usb_ep0_tx(&wired_idle, 1, wLen);
            return;
        }
    }
    if (wIndex == wired_audio_as_ifnum() && wired_channels() && g_usb_cfg) {
        if (bmReq == 0x81 && bReq == 10) {
            usb_ep0_tx(&wired_alt, 1, wLen);
            return;
        }
        if (bmReq == 1 && bReq == 11) {
            if (wVal > 1) {
                USB_EPCTRL(0) |= 0x10001;
                return;
            }
            if (!wired_flush_audio())
                return;
            USB_EPCOMPLETE = 1 << 4;
            wired_alt = wVal;
            USB_EPCTRL(4) = wVal ? (1u << 7) | (1u << 2) : 0;
            if (wVal) {
                unsigned max = 96 * wired_channels();
                USB_OCRAM->qhd[8].cap = (max << 16) | (1u << 30);
                usb_start_dtd(8, USB_OCRAM->iso, max);
            }
            usb_ep0_ack();
            return;
        }
    }
#endif

    /* Vendor HID configuration interface (feature report 0x10). */
    if (wIndex == wired_cfg_ifnum()) {
        if (bmReq == 0x21u && bReq == 0x09u &&
            ((wVal >> 8) != 3u || (wVal & 255u) != HID_CFG_REPORT)) {
            /* A host speaking the gamepad protocol (e.g. Steam/SDL
             * rumble output report 0x10) to this collection instead of
             * the gamepad interface: both share the profile VID/PID, so
             * a host that picks the wrong HID collection sends its
             * packets here, where they used to vanish silently. Log
             * report id + type so the host log can tell that apart
             * from a host that never sends rumble at all. */
            uint8_t pkt[2] = {(uint8_t)wVal, (uint8_t)(wVal >> 8)};
            host_log_add(HOST_LOG_USB_EP0, g_controller_profile, HOST_LOG_REJECTED, pkt,
                         sizeof(pkt));
            wired_bad++;
            USB_EPCTRL(0) |= 0x10001;
            return;
        }
        if (bmReq == 0x81u && bReq == 0x06u && wVal == 0x2200u) {
            usb_ep0_tx(k_cfg_hid_report, sizeof(k_cfg_hid_report), wLen);
            return;
        }
        if (bmReq == 0x81u && bReq == 0x06u && wVal == 0x2100u) {
            usb_ep0_tx(k_cfg_hid_desc, 9u, wLen);
            return;
        }
        if (bmReq == 0xA1u && bReq == 0x01u && (wVal >> 8) == 3u) {
            uint8_t b[65];
            b[0] = HID_CFG_REPORT;
            for (uint32_t i = 0u; i < 64u; ++i)
                b[1u + i] = g_hid_cfg_state[i];
            usb_ep0_tx(b, 65u, wLen);
            return;
        }
        if (bmReq == 0x21u && bReq == 0x09u && (wVal >> 8) == 3u && wLen &&
            wLen <= sizeof(USB_OCRAM->ctrl_rx)) {
            g_hid_cfg_set_len = (uint8_t)wLen;
            usb_start_dtd(0u, USB_OCRAM->ctrl_rx, wLen);
            return;
        }
        if (bmReq == 0x21u && bReq == 0x0Au) {
            usb_ep0_ack();
            return;
        }
        if (bmReq == 0xA1u && bReq == 0x02u) {
            static uint8_t z = 0u;
            usb_ep0_tx(&z, 1u, wLen);
            return;
        }
    }

    if ((bmReq & 0x60u) == 0x00u) {
        /* Standard requests */
        if (bReq == 0x05u) {
            /* SET_ADDRESS (USBADRA bit 24 auto-advances after status IN) */
            USB_DEVICEADDR = ((uint32_t)(wVal & 0x7Fu) << 25) | (1u << 24);
            usb_ep0_ack();
        } else if (bReq == 0x06u) {
            /* GET_DESCRIPTOR */
            uint8_t dtype = (uint8_t)(wVal >> 8);
            uint8_t didx = (uint8_t)(wVal & 0xFFu);
            if (dtype == 0x01u) {
                const uint8_t *desc =
                    usb_has_xusb(g_controller_profile) ? k_xbox_dev_desc : k_dev_desc;
                usb_ep0_tx(desc, 18u, wLen);
            } else if (dtype == 0x02u || dtype == 0x07u) {
                uint16_t len =
                    usb_profile_config(USB_OCRAM->ep0_buf, sizeof(USB_OCRAM->ep0_buf),
                                       g_controller_profile, usb_high_speed(), dtype == 7u);
                usb_ep0_tx(USB_OCRAM->ep0_buf, len, wLen);
            } else if (dtype == 0x06u) {
                uint8_t qualifier[10] = {10u, 6u, 0u, 2u, 2u, 0u, 0u, 64u, 1u, 0u};
                if (usb_has_xusb(g_controller_profile)) {
                    qualifier[4] = 0xefu;
                    qualifier[5] = 2u;
                    qualifier[6] = 1u;
                }
                if (usb_no_cdc() && !wired_channels()) {
                    qualifier[4] = 0u;
                    qualifier[5] = 0u;
                    qualifier[6] = 0u;
                }
                usb_ep0_tx(qualifier, sizeof(qualifier), wLen);
            } else if (dtype == 0x03u) {
                if (didx == 0u)
                    usb_ep0_tx(k_str0, sizeof(k_str0), wLen);
                else if (didx == 1u)
                    usb_ep0_tx(k_str1, sizeof(k_str1), wLen);
                else if (didx == 2u && usb_has_xusb(g_controller_profile))
                    usb_ep0_tx(k_str_xbox, sizeof(k_str_xbox), wLen);
                else if (didx == 2u)
                    usb_ep0_tx(k_str2, sizeof(k_str2), wLen);
                else {
                    unsigned sn = usb_serial_string(USB_OCRAM->ep0_buf, '1');
                    if (sn)
                        usb_ep0_tx(USB_OCRAM->ep0_buf, sn, wLen);
                    else
                        usb_ep0_tx(k_str3, sizeof(k_str3), wLen);
                }
            } else {
                USB_EPCTRL(0) |= (1u << 16) | (1u << 0); /* STALL */
            }
        } else if (bReq == 0x09u) {
            /* SET_CONFIGURATION */
            if (wVal > 1u) {
                USB_EPCTRL(0) |= (1u << 16) | 1u;
                return;
            }
            g_usb_cfg = (uint8_t)(wVal & 0xFFu);
#if STADIA_A16
            wired_alt = 0;
            wired_reply_clear();
            USB_EPCTRL(4) = 0;
            if (!wired_flush_audio())
                return;
            for (unsigned idx = 6; idx < 8; idx++)
                USB_OCRAM->qhd[idx].cap = ((wired_xbox() ? 32u : 64u) << 16) | (1u << 29);
#endif
            g_usb_dtr = 0u;
            USB_EPFLUSH = (1u << 2) | (1u << 18) | (1u << 3) | (1u << 19)
#if STADIA_A16
                          | (1u << 21) /* EP5 IN */
#endif
                ;
            for (uint32_t t = 0u; t < 200000u && USB_EPFLUSH; ++t) {
            }
#if STADIA_A16
            for (uint32_t idx = 4u; idx < 12u; ++idx) {
#else
            for (uint32_t idx = 4u; idx < 8u; ++idx) {
#endif
                USB_OCRAM->dtd[idx].token = 0u;
                USB_OCRAM->qhd[idx].token = 0u;
                USB_OCRAM->qhd[idx].next_dtd = 1u;
            }
            if (!g_usb_cfg) {
                if (usb_has_xusb(g_controller_profile))
                    bt_set_rumble(0u, 0u);
                USB_EPCTRL(1) = USB_EPCTRL(2) = USB_EPCTRL(3) = 0u;
#if STADIA_A16
                USB_EPCTRL(5) = 0u;
#endif
                usb_ep0_ack();
                return;
            }
            g_usb_bulk_mps = usb_high_speed() ? 512u : 64u;
            USB_OCRAM->qhd[4].cap = ((uint32_t)g_usb_bulk_mps << 16) | (1u << 29);
            USB_OCRAM->qhd[5].cap = ((uint32_t)g_usb_bulk_mps << 16) | (1u << 29);
            USB_EPCTRL(1) = (3u << 18) | (1u << 23) | (1u << 22); /* EP1 IN Interrupt */
            USB_EPCTRL(2) = (2u << 2) | (1u << 7) | (1u << 6) | (2u << 18) | (1u << 23) |
                            (1u << 22); /* EP2 OUT+IN Bulk */
            usb_start_dtd(4u, USB_OCRAM->bulk_rx, g_usb_bulk_mps);
            if (usb_has_xusb(g_controller_profile)) {
                USB_EPCTRL(3) =
                    (3u << 2) | (1u << 7) | (1u << 6) | (3u << 18) | (1u << 23) | (1u << 22);
                usb_start_dtd(6u, USB_OCRAM->xbox_rx,
#if STADIA_A17
                              wired_xbox() ? 32u :
#endif
                                           sizeof(USB_OCRAM->xbox_rx));
            } else
                USB_EPCTRL(3) = 0u;
#if STADIA_A16
            /* EP5 IN: vendor HID configuration interrupt endpoint.
             * Queue head 11 (2*5+1), MPS 9 = report ID + 8-byte report. */
            USB_OCRAM->qhd[11].cap = (9u << 16);
            USB_OCRAM->qhd[11].token = 0u;
            USB_OCRAM->qhd[11].next_dtd = 1u;
            USB_OCRAM->dtd[11].token = 0u;
            USB_EPCTRL(5) = (3u << 18) | (1u << 23) | (1u << 22);
#endif
            g_usb_xbox_frame = (uint16_t)((USB_FRINDEX - 32u) & 0x3fffu);
            usb_ep0_ack();
        } else if (bReq == 0x08u) {
            usb_ep0_tx((const void *)&g_usb_cfg, 1u, wLen);
        } else if (bReq == 0x00u) {
            uint8_t st[2] = {0u, 0u};
            usb_ep0_tx(st, 2u, wLen);
        } else if (bReq == 0x0Au) {
            uint8_t alt = 0u;
            usb_ep0_tx(&alt, 1u, wLen);
        } else if (bReq == 0x01u && (bmReq & 31u) == 2u && wVal == 0u) {
            uint32_t ep = wIndex & 15u;
#if STADIA_A16
            if (ep <= 5u) {
#else
            if (ep <= 3u) {
#endif
                uint32_t stall = (wIndex & 0x80u) ? (1u << 16) : 1u;
                uint32_t reset = (wIndex & 0x80u) ? (1u << 22) : (1u << 6);
                USB_EPCTRL(ep) = (USB_EPCTRL(ep) & ~stall) | reset;
#if STADIA_A16
                /* Clearing halt must re-arm the OUT dTD, otherwise host
                 * rumble writes (Steam/SDL) never complete again. */
                if (ep == 3u && !(wIndex & 0x80u) && g_usb_cfg)
                    usb_start_dtd(6u, USB_OCRAM->xbox_rx,
#if STADIA_A17
                                  wired_xbox() ? 32u :
#endif
                                               64u);
#endif
                usb_ep0_ack();
            } else
                USB_EPCTRL(0) |= (1u << 16) | 1u;
        } else {
            usb_ep0_ack();
        }
    } else if ((bmReq & 0x60u) == 0x20u && wIndex == 0u) {
        /* CDC Class requests */
        if (bReq == 0x20u) {
            /* SET_LINE_CODING (7 bytes OUT) */
            if (wLen != 7u || (bmReq & 0x80u)) {
                USB_EPCTRL(0) |= (1u << 16) | 1u;
                return;
            }
            usb_start_dtd(0u, USB_OCRAM->line_coding, 7u);
            usb_ep0_ack();
        } else if (bReq == 0x21u) {
            /* GET_LINE_CODING */
            usb_ep0_tx(USB_OCRAM->line_coding, 7u, wLen);
        } else if (bReq == 0x22u) {
            /* SET_CONTROL_LINE_STATE (DTR = bit 0) */
            g_usb_dtr = (uint8_t)(wVal & 1u);
            usb_ep0_ack();
        } else {
            usb_ep0_ack();
        }
    } else {
#if STADIA_A16
        /* Includes gamepad SET_REPORTs we refuse for length/type and
         * any other class request to the gamepad interface. */
        usb_ep0_stall_gamepad(bmReq, bReq, wVal, wIndex, wLen);
#else
        USB_EPCTRL(0) |= (1u << 16) | 1u;
#endif
    }
}

static void usb_cdc_suspend(void) {
#if STADIA_A16
    wired_alt = 0;
#endif
    /* Detach from USB host and power down USBPHY1 analog blocks for low-power sleep */
    USB_USBCMD &= ~1u;
    USB_EPFLUSH = 0xFFFFFFFFu;
    for (uint32_t t = 0u; t < 200000u && USB_EPFLUSH; ++t) {
    }
    USB_USBSTS = 0xFFFFFFFFu;
    USBPHY_PWD = 0xFFFFFFFFu;     /* Power down all analog USBPHY1 blocks */
    USBPHY_CTRL_SET = (1u << 30); /* CLKGATE (leave SFTRST=0 and PHCD=0 for clean wake) */
    g_usb_cfg = 0u;
    g_usb_dtr = 0u;
    g_cdc_rx_head = 0u;
    g_cdc_rx_tail = 0u;
    g_cdc_tx_head = 0u;
    g_cdc_tx_tail = 0u;
    g_cdc_tx_zlp = 0u;
}

static void usb_cdc_tx_kick(void) {
    if (!g_usb_cfg || !g_usb_dtr) {
        g_cdc_tx_head = 0u;
        g_cdc_tx_tail = 0u;
        g_cdc_tx_zlp = 0u;
        return;
    }
    if ((USB_EPSTAT & (1u << 18)) != 0u || (USB_OCRAM->dtd[5].token & (1u << 7)) != 0u) {
        return;
    }
    uint32_t n = 0u;
    while (n < g_usb_bulk_mps && g_cdc_tx_tail != g_cdc_tx_head) {
        USB_OCRAM->bulk_tx[n++] = g_cdc_tx_ring[g_cdc_tx_tail];
        g_cdc_tx_tail = (g_cdc_tx_tail + 1u) & 1023u;
    }
    if (n > 0u) {
        g_cdc_tx_zlp = (n == g_usb_bulk_mps) ? 1u : 0u;
        usb_start_dtd(5u, USB_OCRAM->bulk_tx, n);
    } else if (g_cdc_tx_zlp) {
        g_cdc_tx_zlp = 0u;
        usb_start_dtd(5u, USB_OCRAM->bulk_tx, 0u);
    }
}

/* Retire everything that belongs to a configured host session.  Used both for
 * a real bus reset and for a physical unplug (some hosts never send one). */
static void usb_cdc_clear_host_state(void) {
    USB_DEVICEADDR = 0u;
#if STADIA_A16
    wired_alt = wired_set_len = 0;
    wired_reply_clear();
    wired_sw_enabled = 1;
    wired_sw_mode = wired_sw_led = 0;
    g_player_index = 0;
#endif
    g_usb_cfg = 0u;
    g_usb_dtr = 0u;
    if (usb_has_xusb(g_controller_profile))
        bt_set_rumble(0u, 0u);
    g_cdc_tx_head = 0u;
    g_cdc_tx_tail = 0u;
    g_cdc_tx_zlp = 0u;
}

static void usb_cdc_poll(void) {
    uint32_t sts = USB_USBSTS;
    if (sts & (1u << 6)) {
        /* USB Bus Reset */
        USB_USBSTS = (1u << 6);
        USB_EPSETUPSR = USB_EPSETUPSR;
        USB_EPCOMPLETE = USB_EPCOMPLETE;
        USB_EPFLUSH = 0xFFFFFFFFu;
        while (USB_EPFLUSH) {
        }
        usb_cdc_clear_host_state();
    }
    if (sts & 1u) {
        USB_USBSTS = 1u;
    }
    if (USB_EPSETUPSR & 1u) {
        usb_handle_setup();
    }
    uint32_t comp = USB_EPCOMPLETE;
    if (comp) {
        USB_EPCOMPLETE = comp;
#if STADIA_A16
        if ((comp & 1u) && g_hid_cfg_set_len) {
            unsigned n = g_hid_cfg_set_len;
            unsigned off = (n >= 1u && USB_OCRAM->ctrl_rx[0] == HID_CFG_REPORT) ? 1u : 0u;
            g_hid_cfg_set_len = 0u;
            if (off >= n || USB_OCRAM->ctrl_rx[off] != HID_CFG_MAGIC) {
                /* Feature report 0x10 on the config interface without
                 * our magic: a host speaking the gamepad protocol to
                 * the wrong collection (Steam/SDL rumble is also
                 * report 0x10, and both collections share the profile
                 * VID/PID). This used to vanish into the config error
                 * reply; log it as rejected so the host log can tell
                 * "sent to the wrong collection" from "never sent".
                 * The packet still reaches the config handler, which
                 * answers with its usual error frame. */
                host_log_add(HOST_LOG_USB_EP0, g_controller_profile, HOST_LOG_REJECTED,
                             USB_OCRAM->ctrl_rx, n);
                wired_bad++;
            }
            for (unsigned i = 0u; i + off < n && i < 64u; ++i)
                g_hid_cfg_cmd[i] = USB_OCRAM->ctrl_rx[i + off];
            g_hid_cfg_cmd_pending = 1u;
            usb_ep0_ack();
        } else if ((comp & 1) && wired_set_len) {
            unsigned token = USB_OCRAM->dtd[0].token;
            unsigned set_len = wired_set_len;
            wired_set_len = 0;
            int ok;
            if ((token & 0x7fff0068) || USB_OCRAM->ctrl_rx[0] != wired_set_id) {
                /* wired_output() never sees these; log the refusal here. */
                host_log_add(HOST_LOG_USB_EP0,
                             wired_xbox() ? PROFILE_XBOX : g_controller_profile,
                             HOST_LOG_REJECTED, USB_OCRAM->ctrl_rx, set_len);
                ok = 0;
            } else
                ok = wired_output(USB_OCRAM->ctrl_rx, set_len, HOST_LOG_USB_EP0);
            if (ok) {
                wired_out_count++;
                usb_ep0_ack();
            } else {
                wired_bad++;
                USB_EPCTRL(0) |= 0x10001;
            }
        }
        if ((comp & (1 << 4)) && wired_alt) {
            unsigned max = 96 * wired_channels(), t = USB_OCRAM->dtd[8].token,
                     rem = (t >> 16) & 0x7fff;
            if (rem <= max && !(t & 0x68) && !((max - rem) % (wired_channels() * 2))) {
                wired_packets++;
                wired_pcm(USB_OCRAM->iso, max - rem);
            } else
                wired_drops++;
            usb_start_dtd(8, USB_OCRAM->iso, max);
        }
#endif
        if (comp & (1u << 2)) {
            /* EP2 OUT Bulk RX complete */
            uint32_t rem = (USB_OCRAM->dtd[4].token >> 16) & 0x7FFFu;
            uint32_t got = (rem <= g_usb_bulk_mps) ? (g_usb_bulk_mps - rem) : 0u;
            for (uint32_t i = 0u; i < got; ++i) {
                uint32_t next = (g_cdc_rx_head + 1u) & 255u;
                if (next != g_cdc_rx_tail) {
                    g_cdc_rx_ring[g_cdc_rx_head] = USB_OCRAM->bulk_rx[i];
                    g_cdc_rx_head = next;
                }
            }
            usb_start_dtd(4u, USB_OCRAM->bulk_rx, g_usb_bulk_mps);
        }
        if ((comp & (1u << 3)) && g_usb_cfg && usb_has_xusb(g_controller_profile)) {
            uint32_t token = USB_OCRAM->dtd[6].token;
            uint32_t rem = (token >> 16) & 0x7fffu;
#if STADIA_A16
            unsigned posted = 64;
#if STADIA_A17
            if (wired_xbox())
                posted = 32;
#endif
            if (rem > posted || (token & 0x68)) {
                /* Transfer error: wired_output() never sees the packet. */
                host_log_add(HOST_LOG_USB_OUT,
                             wired_xbox() ? PROFILE_XBOX : g_controller_profile,
                             HOST_LOG_REJECTED, USB_OCRAM->xbox_rx,
                             rem <= posted ? posted - rem : posted);
                wired_bad++;
            } else if (wired_output(USB_OCRAM->xbox_rx, posted - rem, HOST_LOG_USB_OUT))
                wired_out_count++;
            else
                wired_bad++;
#else
            uint32_t got = rem <= 32u ? 32u - rem : 0u;
            uint8_t left, right;
            int ok = !(token & 0x68u) &&
                     profile_xusb_rumble(USB_OCRAM->xbox_rx, got, &left, &right);
            if (ok) {
                bt_set_rumble(left, right);
                wired_out_count++;
            } else
                wired_bad++;
            host_log_add(HOST_LOG_USB_OUT, g_controller_profile,
                         ok ? host_log_result_motor() : HOST_LOG_REJECTED, USB_OCRAM->xbox_rx,
                         got);
#endif
            usb_start_dtd(6u, USB_OCRAM->xbox_rx,
#if STADIA_A17
                          posted
#else
                          sizeof(USB_OCRAM->xbox_rx)
#endif
            );
        }
    }
    usb_cdc_tx_kick();
    if (g_usb_cfg && usb_has_xusb(g_controller_profile) && g_usb_xbox_valid) {
        uint16_t frame = (uint16_t)(USB_FRINDEX & 0x3fffu);
        if (((frame - g_usb_xbox_frame) & 0x3fffu) >= usb_in_period() &&
            !(USB_EPSTAT & (1u << 19)) && !(USB_OCRAM->dtd[7].token & (1u << 7))) {
#if STADIA_A16
            unsigned n = wired_reply_pop(USB_OCRAM->xbox_tx);
            if (!n)
                n = wired_input(USB_OCRAM->xbox_tx);
            usb_start_dtd(7, USB_OCRAM->xbox_tx, n);
            wired_in_count++;
#else
            for (uint32_t i = 0u; i < 20u; ++i)
                USB_OCRAM->xbox_tx[i] = g_usb_xbox_latest[i];
            usb_start_dtd(7u, USB_OCRAM->xbox_tx, 20u);
#endif
            g_usb_xbox_frame = frame;
        }
    }
}

static void usb_xbox_update(const pro_input_t *in) {
#if STADIA_A16
    wired_state = *in;
#endif
    if (!usb_has_xusb(g_controller_profile))
        return;
    /* Pack only on change: this runs every main-loop pass, the host
     * polls the packed report at its own interval. */
    static pro_input_t packed;
    static uint8_t packed_profile = 0xFFu;
    if (g_usb_xbox_valid && packed_profile == g_controller_profile &&
        packed.btn_right == in->btn_right && packed.btn_shared == in->btn_shared &&
        packed.btn_left == in->btn_left && packed.lx == in->lx && packed.ly == in->ly &&
        packed.rx == in->rx && packed.ry == in->ry && packed.lt == in->lt && packed.rt == in->rt)
        return;
    packed = *in;
    packed_profile = g_controller_profile;
    profile_xusb_input(in, g_usb_xbox_latest);
    g_usb_xbox_valid = 1u;
}

static __attribute__((unused)) int usb_cdc_getc(uint8_t *out) {
    if (g_cdc_rx_tail == g_cdc_rx_head) {
        return -1;
    }
    *out = g_cdc_rx_ring[g_cdc_rx_tail];
    g_cdc_rx_tail = (g_cdc_rx_tail + 1u) & 255u;
    return 0;
}

static void usb_cdc_write(const uint8_t *data, uint32_t len) {
    if (!g_usb_cfg || !g_usb_dtr) {
        g_cdc_tx_head = 0u;
        g_cdc_tx_tail = 0u;
        g_cdc_tx_zlp = 0u;
        return;
    }
    for (uint32_t i = 0u; i < len; ++i) {
        uint32_t next = (g_cdc_tx_head + 1u) & 1023u;
        if (next == g_cdc_tx_tail) {
            break; /* Drop excess rather than stalling main loop / BT UART */
        }
        g_cdc_tx_ring[g_cdc_tx_head] = data[i];
        g_cdc_tx_head = next;
    }
    usb_cdc_tx_kick();
}

static void usb_cdc_puts(const char *s) {
    uint32_t len = 0u;
    while (s[len])
        ++len;
    usb_cdc_write((const uint8_t *)s, len);
}

static void usb_cdc_put_u32(uint32_t v) {
    char buf[12];
    int i = 0;
    if (v == 0u) {
        buf[i++] = '0';
    } else {
        char tmp[12];
        int t = 0;
        while (v > 0u) {
            tmp[t++] = (char)('0' + (v % 10u));
            v /= 10u;
        }
        while (t > 0) {
            buf[i++] = tmp[--t];
        }
    }
    usb_cdc_write((const uint8_t *)buf, (uint32_t)i);
}

static void usb_cdc_put_i32(int32_t v) {
    if (v < 0) {
        usb_cdc_puts("-");
        usb_cdc_put_u32((uint32_t)(-(v + 1)) + 1u);
    } else {
        usb_cdc_put_u32((uint32_t)v);
    }
}

static void usb_cdc_put_hex8(uint8_t v) {
    static const char hx[] = "0123456789ABCDEF";
    uint8_t b[2] = {(uint8_t)hx[v >> 4], (uint8_t)hx[v & 0x0Fu]};
    usb_cdc_write(b, 2u);
}

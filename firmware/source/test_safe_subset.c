/* Host tests for the safe firmware subset: SDP HID attributes, BLE PPCP
 * and handle layout, USB configuration descriptors (CDC IAD, config-HID
 * MPS/bcdHID), EP5 queue-head capacity and the MAC-derived USB serial. */
#include <assert.h>
#include <stdint.h>
#include <string.h>

#define STADIA_USB_HOST_TEST 1
#ifndef STADIA_XBOX_BLE
#define STADIA_XBOX_BLE 1
#endif
#ifndef STADIA_DS_PC
#define STADIA_DS_PC 1
#endif
#define STADIA_A15 1
#define STADIA_A16 1
#define STADIA_A17 1
#define STADIA_A20 1
#define STADIA_TRIMODE 1
#define STADIA_BLE_PROFILE 1
#define STADIA_BLE_STOCK_REPORT 1
#define ECB 1
#define CBC 0
#define CTR 0

#include "bt_hid.h"
#include "usb_cdc.h"
#include "report_pacer.h"

/* Stubs for callbacks main.c normally provides. */
volatile uint32_t g_usb_test_regs[128];
volatile uint32_t g_usb_test_phy[64];
usb_ocram_t g_usb_test_ocram;
void bt_uart_write(const uint8_t *data, uint32_t len) {
    (void)data;
    (void)len;
}
void bt_log_acl_tx(uint16_t cid, const uint8_t *payload, uint16_t plen) {
    (void)cid;
    (void)payload;
    (void)plen;
}
void bt_acl_completed(void) {
}
void bt_set_rumble(uint8_t left_pct, uint8_t right_pct) {
    (void)left_pct;
    (void)right_pct;
}
void ble_send(uint16_t cid, const uint8_t *p, uint16_t n) {
    (void)cid;
    (void)p;
    (void)n;
}
void ble_command(uint16_t opcode, const uint8_t *p, uint8_t n) {
    (void)opcode;
    (void)p;
    (void)n;
}
uint32_t ble_clock(void) {
    return 0;
}
uint8_t ble_battery(void) {
    return 90;
}
/* AES is only referenced by SMP helpers this test never calls. */
void AES_init_ctx(struct AES_ctx *ctx, const uint8_t *key) {
    (void)ctx;
    (void)key;
}
void AES_ECB_encrypt(const struct AES_ctx *ctx, uint8_t *buf) {
    (void)ctx;
    (void)buf;
}
static void wired_pcm(const uint8_t *p, unsigned n) {
    (void)p;
    (void)n;
}

static int contains(const uint8_t *b, unsigned n, const uint8_t *pat, unsigned m) {
    for (unsigned i = 0; i + m <= n; ++i)
        if (!memcmp(b + i, pat, m))
            return 1;
    return 0;
}

static void sdp(void) {
    static uint8_t rec[640];
    for (uint8_t profile = 0; profile < PROFILE_COUNT; ++profile) {
        g_controller_profile = profile;
        uint16_t n = sdp_build_hid_record(rec);
        assert(n > 3 && n <= sizeof(rec));
        assert(rec[0] == 0x36 && ((rec[1] << 8) | rec[2]) == n - 3);
        /* NormallyConnectable at 0x020D, BootDevice=false at 0x020E. */
        static const uint8_t normally[] = {0x09, 0x02, 0x0d, 0x28, 0x01};
        static const uint8_t boot[] = {0x09, 0x02, 0x0e, 0x28, 0x00};
        static const uint8_t langid[] = {0x09, 0x02, 0x07, 0x35, 0x08, 0x35, 0x06,
                                         0x09, 0x04, 0x09, 0x09, 0x01, 0x00};
        static const uint8_t sdp_disable[] = {0x09, 0x02, 0x08, 0x28, 0x00};
        static const uint8_t battery[] = {0x09, 0x02, 0x09, 0x28, 0x01};
        static const uint8_t remote_wake[] = {0x09, 0x02, 0x0a, 0x28, 0x00};
        static const uint8_t supervision[] = {0x09, 0x02, 0x0c, 0x09, 0x0c, 0x80};
        assert(contains(rec, n, normally, sizeof(normally)));
        assert(contains(rec, n, boot, sizeof(boot)));
        assert(contains(rec, n, langid, sizeof(langid)));
        assert(contains(rec, n, sdp_disable, sizeof(sdp_disable)));
        assert(contains(rec, n, battery, sizeof(battery)));
        assert(contains(rec, n, remote_wake, sizeof(remote_wake)));
        assert(contains(rec, n, supervision, sizeof(supervision)));
        /* HIDDeviceReleaseNumber: BCD 99.99 in emulated profiles, the
         * stock Stadia 1.00 in the native profile. */
        uint8_t release[] = {0x09, 0x02, 0x00, 0x09, 0x99, 0x99};
        if (profile == PROFILE_STADIA || profile == PROFILE_STADIA_BLE) {
            release[4] = 0x01;
            release[5] = 0x00;
        }
        assert(contains(rec, n, release, sizeof(release)));
        /* PnP record version likewise. */
        uint16_t m = sdp_build_pnp_record(rec);
        uint8_t pnp_version[] = {0x09, 0x02, 0x03, 0x09, 0x99, 0x99};
        if (profile == PROFILE_STADIA || profile == PROFILE_STADIA_BLE) {
            pnp_version[4] = 0x01;
            pnp_version[5] = 0x00;
        }
        assert(contains(rec, m, pnp_version, sizeof(pnp_version)));
    }
}

static void ble_ppcp(void) {
    uint8_t v[300];
    /* PPCP declaration/value inside the GAP service (handles 6/7). */
    assert(k_ble_attrs[6].uuid == 0x2803 && k_ble_attrs[7].uuid == 0x2a04);
    assert(ble_attr_value(7, v) == 8);
    assert(v[0] == 6 && v[1] == 0 && v[2] == 9 && v[3] == 0); /* 7.5..11.25 ms */
    assert(v[4] == 0 && v[5] == 0);                           /* latency 0 */
    assert(v[6] == 200 && v[7] == 0);                         /* 2 s timeout */
    /* Handles after PPCP shifted by two. */
    assert(k_ble_attrs[8].uuid == 0x2800 && ble_attr_value(8, v) == 2 && v[0] == 0x01 &&
           v[1] == 0x18);
    assert(k_ble_attrs[10].uuid == 0x2a05 && k_ble_attrs[17].uuid == 0x2a19);
    assert(k_ble_attrs[25].uuid == 0x2a4d && k_ble_attrs[26].uuid == 0x2902);
    assert(k_ble_attrs[37].uuid == 0xff11 && k_ble_attrs[39].uuid == 0xff12);
    /* DIS PnP ID (handle 14): Xbox identity BCD 99.99, Stadia identity
     * the stock 1.00 (little-endian on the wire). */
    for (int xbox = 0; xbox <= 1; ++xbox) {
        g_xbox_ble = (uint8_t)xbox;
        assert(ble_attr_value(14, v) == 7);
        if (xbox)
            assert(v[5] == 0x99 && v[6] == 0x99);
        else
            assert(v[5] == 0x00 && v[6] == 0x01);
    }
    g_xbox_ble = 0;
    /* Appended DIS instance (41..49): existing handles unchanged. */
    assert(BLE_LAST_HANDLE == 49);
    assert(ble_service_end(1) == 7 && ble_service_end(35) == 40);
    assert(ble_service_end(41) == BLE_LAST_HANDLE);
    assert(k_ble_attrs[41].uuid == 0x2800 && ble_attr_value(41, v) == 2 && v[0] == 0x0a &&
           v[1] == 0x18);
    assert(k_ble_attrs[43].uuid == 0x2a29 && k_ble_attrs[45].uuid == 0x2a24 &&
           k_ble_attrs[47].uuid == 0x2a25 && k_ble_attrs[49].uuid == 0x2a26);
    for (unsigned i = 0; i < 6; i++)
        g_ble.own[i] = (uint8_t)(0x66 - 0x11 * i);
    assert(ble_attr_value(47, v) == 12 && memcmp(v, "112233445566", 12) == 0);
    g_xbox_ble = 1;
    assert(ble_attr_value(43, v) == 9 && memcmp(v, "Microsoft", 9) == 0);
    assert(ble_attr_value(49, v) == 5 && memcmp(v, "99.99", 5) == 0);
    g_xbox_ble = 0;
    assert(ble_attr_value(43, v) == 6 && memcmp(v, "Google", 6) == 0);
    assert(ble_attr_value(45, v) == 17 && memcmp(v, "Stadia Controller", 17) == 0);
    assert(ble_attr_value(49, v) == 4 && memcmp(v, "1.00", 4) == 0);
}

static void walk_config(const uint8_t *d, unsigned n) {
    unsigned p = 0;
    int saw_iad_cdc = 0, saw_ep85 = 0;
    while (p < n) {
        assert(d[p] >= 2 && p + d[p] <= n);
        if (d[p] == 8 && d[p + 1] == 0x0b && d[p + 4] == 2 && d[p + 5] == 2)
            saw_iad_cdc = 1;
        if (d[p] == 7 && d[p + 1] == 5 && d[p + 2] == 0x85) {
            saw_ep85 = 1;
            assert((d[p + 4] | (d[p + 5] << 8)) == 9); /* report ID + 8 B */
        }
        p += d[p];
    }
    assert(p == n);
    assert(saw_ep85);
    if (!usb_no_cdc())
        assert(saw_iad_cdc);
}

static void usb_descriptors(void) {
    static uint8_t d[256];
    /* Config HID descriptor: bcdHID 1.11 little-endian. */
    assert(k_cfg_hid_desc[0] == 9 && k_cfg_hid_desc[1] == 0x21);
    assert(k_cfg_hid_desc[2] == 0x11 && k_cfg_hid_desc[3] == 0x01);
    for (int no_cdc = 0; no_cdc <= 1; ++no_cdc) {
        g_usb_layout_no_cdc = (uint8_t)no_cdc;
        for (uint8_t profile = 0; profile < PROFILE_COUNT; ++profile) {
            g_controller_profile = profile;
            g_xbox_ble = profile == PROFILE_STADIA_BLE;
            for (int hs = 0; hs <= 1; ++hs)
                for (int other = 0; other <= 1; ++other) {
                    unsigned n = wired_config(d, sizeof(d), hs, other);
                    assert(n > 9 && n <= sizeof(d));
                    assert((unsigned)(d[2] | (d[3] << 8)) == n);
                    walk_config(d, n);
                }
        }
    }
    g_usb_layout_no_cdc = 0;
    /* EP5 IN queue head exists inside the OCRAM workspace. */
    assert(sizeof(USB_OCRAM->qhd) / sizeof(USB_OCRAM->qhd[0]) >= 12);
    assert(sizeof(USB_OCRAM->dtd) / sizeof(USB_OCRAM->dtd[0]) >= 12);
}

static void serial(void) {
    uint8_t b[64];
    g_factory_bt_addr_valid = 0;
    assert(usb_serial_string(b, 'N') == 0);
    /* HCI order is LSB first; serial prints display order. */
    static const uint8_t mac[6] = {0x66, 0x55, 0x44, 0x33, 0x22, 0x11};
    memcpy(g_factory_bt_addr, mac, 6);
    g_factory_bt_addr_valid = 1;
    unsigned n = usb_serial_string(b, 'N');
    assert(n == 2 + 13 * 2 && b[0] == n && b[1] == 3);
    const char *want = "112233445566N";
    for (unsigned i = 0; i < 13; ++i)
        assert(b[2 + 2 * i] == (uint8_t)want[i] && b[3 + 2 * i] == 0);
}

static void signature_change(void) {
    pro_input_t in = {.lx = 2048, .ly = 2048, .rx = 2048, .ry = 2048};
    uint8_t a[WIRELESS_SIGNATURE_SIZE], b[WIRELESS_SIGNATURE_SIZE];
    wireless_input_signature(&in, a);
    in.lx = 3000; /* stick-only move, no button: 0x3F must emit */
    wireless_input_signature(&in, b);
    assert(wireless_signature_changed(a, b));
    assert(!wireless_signature_changed(b, b));
}

int main(void) {
    sdp();
    ble_ppcp();
    usb_descriptors();
    serial();
    signature_change();
    return 0;
}

/* Host tests for small firmware helpers: report pacing, low-battery alert,
 * the XUSB10 compatible-ID descriptor, gamepad polling intervals, the
 * host output-report log, and the Switch Pro report descriptor and SPI
 * flash image. */
#include <assert.h>
#include <stdint.h>
#include <string.h>
#include "controller_profile.h"
#include "usb_profile_desc.h"
#include "report_pacer.h"
#include "battery_alert.h"
#include "switch_rumble.h"
#include "host_log.h"
#include "switch_pro.h"

static void pacer(void) {
    report_pacer_t p = {0};
    uint8_t a[3] = {1, 2, 3}, b[3] = {1, 2, 4};
    assert(report_pacer_due(&p, 0, a, 3, 8000, 20000)); /* first report */
    report_pacer_sent(&p, 0, a, 3);
    assert(!report_pacer_due(&p, 5000, b, 3, 8000, 20000));           /* too soon */
    assert(report_pacer_due(&p, 8000, b, 3, 8000, 20000));            /* changed */
    assert(!report_pacer_due(&p, 15000, a, 3, 8000, 20000));          /* unchanged */
    assert(report_pacer_due(&p, 20000, a, 3, 8000, 20000));           /* keepalive */
    assert(report_pacer_due(&p, 0xFFFFFF00u + 0, a, 3, 8000, 20000)); /* wrap-safe */
    report_pacer_sent(&p, 0xFFFFFF00u, a, 3);
    assert(!report_pacer_due(&p, 0x100u, a, 3, 8000, 20000));
    assert(report_pacer_due(&p, 0x100u + 20000u, a, 3, 8000, 20000));
    report_pacer_reset(&p);
    assert(report_pacer_due(&p, 1, a, 3, 8000, 20000));
}

static void battery(void) {
    battery_alert_t a = {0};
    int done;
    assert(!battery_alert_update(&a, 50, 1, 0) && a.level == 0);
    assert(battery_alert_update(&a, 15, 1, 100) && a.level == 1);
    assert(!battery_alert_update(&a, 14, 1, 200));                      /* once per level */
    assert(battery_alert_motor(&a, 100 + 1000, &done) == 1);            /* first pulse */
    assert(battery_alert_motor(&a, 100 + 130000, &done) == 0 && !done); /* gap */
    assert(battery_alert_motor(&a, 100 + 280000, &done) == 1);          /* second pulse */
    assert(battery_alert_motor(&a, 100 + 600000, &done) == 0 && done && !a.haptic);
    assert(battery_alert_update(&a, 5, 1, 1000000) && a.level == 2);
    uint8_t amber = 0;
    assert(battery_alert_led(&a, 16000000u + 10000u, &amber) && amber == 255u);
    assert(!battery_alert_led(&a, 16000000u + 2000000u, &amber));
    assert(!battery_alert_update(&a, 5, 0, 2000000) && a.level == 0);      /* charging */
    assert(!battery_alert_update(&a, 0xFFFF, 1, 2000000) && a.level == 0); /* unknown */
}

static void descriptors(void) {
    uint8_t d[40];
    assert(usb_xusb_compat(d, 2) == 40u);
    assert(d[0] == 40 && d[4] == 0 && d[5] == 1 && d[6] == 4 && d[8] == 1);
    assert(d[16] == 2 && d[17] == 1 && !memcmp(d + 18, "XUSB10\0\0", 8));
    for (unsigned i = 26; i < 40; ++i)
        assert(d[i] == 0);
    g_controller_profile = PROFILE_STADIA;
    assert(usb_in_interval(1) == 4 && usb_in_interval(0) == 1 && usb_in_period() == 8);
    g_controller_profile = PROFILE_SWITCH;
    assert(usb_in_interval(1) == 6 && usb_in_interval(0) == 4 && usb_in_period() == 32);
}

static void switch_rumble(void) {
    uint8_t l, r;
    /* Neutral blocks are "no vibration", in both host spellings. */
    const uint8_t neutral[8] = {0x00, 0x01, 0x40, 0x40, 0x00, 0x01, 0x40, 0x40};
    assert(!switch_rumble_decode(neutral, &l, &r) && l == 0 && r == 0);
    const uint8_t zero[8] = {0};
    assert(!switch_rumble_decode(zero, &l, &r) && l == 0 && r == 0);
    /* SDL strong effect bytes decode to full strength on both sides. */
    const uint8_t strong[8] = {0x74, 0xC8, 0x3D, 0x72, 0x74, 0xC8, 0x3D, 0x72};
    assert(switch_rumble_decode(strong, &l, &r) && l == 100 && r == 100);
    /* One-sided and quiet effects stay nonzero so ERM motors can start. */
    const uint8_t left_only[8] = {0x74, 0xC8, 0x3D, 0x72, 0x00, 0x01, 0x40, 0x40};
    assert(switch_rumble_decode(left_only, &l, &r) && l == 100 && r == 0);
    const uint8_t quiet[8] = {0x00, 0x02, 0x40, 0x40, 0x00, 0x01, 0x40, 0x40};
    assert(switch_rumble_decode(quiet, &l, &r) && l > 0 && r == 0);
    /* Host spelling variants: zero placeholder, MCU report 0x11. */
    const uint8_t prefixed[3] = {0x00, 0x10, 0x00};
    assert(switch_output_skip(prefixed, 3) == 1u);
    const uint8_t plain[2] = {0x10, 0x00};
    assert(switch_output_skip(plain, 2) == 0u);
    assert(switch_output_is_rumble_only(0x10) && switch_output_is_rumble_only(0x11));
    assert(!switch_output_is_rumble_only(0x01));
}

static void host_log(void) {
    const uint8_t rumble[10] = {0x10, 0x74, 0xC8, 0x3D, 0x72, 0x74, 0xC8, 0x3D, 0x72, 0x00};
    const uint8_t subcmd[12] = {0x01, 0x00, 0x00, 0x01, 0x40, 0x40,
                                0x00, 0x01, 0x40, 0x40, 0x48, 0x01};
    host_log_clear();
    assert(host_log_total() == 0 && !host_log_entry_at(0));
    /* Identical consecutive packets coalesce; seq still counts packets. */
    for (unsigned i = 0; i < 50; i++)
        host_log_add(HOST_LOG_USB_OUT, 0, HOST_LOG_ACCEPTED_RUMBLE, rumble, sizeof(rumble));
    host_log_add(HOST_LOG_USB_EP0, 0, HOST_LOG_ACCEPTED, subcmd, sizeof(subcmd));
    host_log_add(HOST_LOG_USB_EP0, 0, HOST_LOG_ACCEPTED, subcmd, sizeof(subcmd));
    assert(host_log_total() == 2);
    const host_log_entry_t *e = host_log_entry_at(0);
    assert(e->seq == 0 && e->repeats == 50 && e->transport == HOST_LOG_USB_OUT);
    assert(e->profile == 0 && e->result == HOST_LOG_ACCEPTED_RUMBLE && e->len == 10);
    assert(!memcmp(e->data, rumble, sizeof(rumble)) && e->data[10] == 0 && e->data[11] == 0);
    e = host_log_entry_at(1);
    assert(e->seq == 50 && e->repeats == 2 && e->result == HOST_LOG_ACCEPTED);
    /* Same bytes but a different result or length do not coalesce. */
    host_log_add(HOST_LOG_USB_EP0, 0, HOST_LOG_REJECTED, subcmd, sizeof(subcmd));
    host_log_add(HOST_LOG_USB_EP0, 0, HOST_LOG_REJECTED, subcmd, 11);
    assert(host_log_total() == 4);
    /* Page serialization: header, then 20-byte records, at most 2. */
    uint8_t page[HOST_LOG_PAGE_WIRE];
    unsigned n = host_log_page(0, 0x1234, 7, page);
    assert(n == HOST_LOG_HEADER_WIRE + 2 * HOST_LOG_ENTRY_WIRE);
    assert(page[0] == 1 && page[1] == 4 && page[2] == 0 && page[3] == 2);
    assert(page[4] == 0x34 && page[5] == 0x12 && page[6] == 7 && page[7] == 0);
    assert(page[8] == 0 && page[9] == 0 && page[10] == 50 && page[11] == 0);
    assert(page[12] == HOST_LOG_USB_OUT && page[13] == 0);
    assert(page[14] == HOST_LOG_ACCEPTED_RUMBLE && page[15] == 10);
    assert(!memcmp(page + 16, rumble, sizeof(rumble)));
    n = host_log_page(3, 0, 0, page);
    assert(n == HOST_LOG_HEADER_WIRE + HOST_LOG_ENTRY_WIRE && page[3] == 1);
    n = host_log_page(4, 0, 0, page); /* past the end: empty page */
    assert(n == HOST_LOG_HEADER_WIRE && page[1] == 4 && page[2] == 4 && page[3] == 0);
    /* The ring keeps the newest 32 records, oldest first. */
    host_log_clear();
    for (unsigned i = 0; i < 40; i++) {
        uint8_t pkt[2] = {0x10, (uint8_t)i};
        host_log_add(HOST_LOG_BLUETOOTH, 0, HOST_LOG_ACCEPTED_NO_RUMBLE, pkt, sizeof(pkt));
    }
    assert(host_log_total() == HOST_LOG_CAPACITY);
    assert(host_log_entry_at(0)->seq == 8 && host_log_entry_at(0)->data[1] == 8);
    assert(host_log_entry_at(31)->seq == 39 && host_log_entry_at(31)->data[1] == 39);
    assert(!host_log_entry_at(32));
    /* Long packets keep their length (capped) and first 12 bytes. */
    uint8_t big[300];
    for (unsigned i = 0; i < sizeof(big); i++)
        big[i] = (uint8_t)i;
    host_log_clear();
    host_log_add(HOST_LOG_USB_OUT, 4, HOST_LOG_ACCEPTED_RUMBLE, big, sizeof(big));
    e = host_log_entry_at(0);
    assert(e->seq == 0 && e->len == 255 && !memcmp(e->data, big, HOST_LOG_DATA));
    /* Motor state decides between the two accepted-with-motor results. */
    g_rumble_l = g_rumble_r = 0;
    assert(host_log_result_motor() == HOST_LOG_ACCEPTED_NO_RUMBLE);
    g_rumble_r = 40;
    assert(host_log_result_motor() == HOST_LOG_ACCEPTED_RUMBLE);
    g_rumble_r = 0;
    host_log_clear();
    assert(host_log_total() == 0);
}

/* Walk the Switch Pro report descriptor the way a HID parser does and
 * check every report's size in bits (the ID byte itself is not counted
 * in the descriptor). All seven reports must be 63 payload bytes. */
static void switch_descriptor(void) {
    assert(sizeof(k_switch_pro_report_desc) == 203u);
    unsigned bits[3][256] = {{0}};
    unsigned report_id = 0, size = 0, count = 0;
    const uint8_t *d = k_switch_pro_report_desc;
    for (unsigned i = 0; i < sizeof(k_switch_pro_report_desc);) {
        uint8_t prefix = d[i++];
        unsigned len = prefix & 3u;
        if (len == 3u)
            len = 4u;
        unsigned value = 0;
        for (unsigned j = 0; j < len; j++)
            value |= (unsigned)d[i + j] << (8u * j);
        i += len;
        switch (prefix & 0xFCu) {
        case 0x84u: /* Report ID */
            report_id = value;
            break;
        case 0x74u: /* Report Size */
            size = value;
            break;
        case 0x94u: /* Report Count */
            count = value;
            break;
        case 0x80u: /* Input */
            bits[0][report_id] += size * count;
            break;
        case 0x90u: /* Output */
            bits[1][report_id] += size * count;
            break;
        case 0xB0u: /* Feature */
            bits[2][report_id] += size * count;
            break;
        default:
            break;
        }
    }
    assert(bits[0][0x30] == 63u * 8u && bits[0][0x21] == 63u * 8u && bits[0][0x81] == 63u * 8u);
    assert(bits[1][0x01] == 63u * 8u && bits[1][0x10] == 63u * 8u && bits[1][0x80] == 63u * 8u &&
           bits[1][0x82] == 63u * 8u);
    for (unsigned t = 0; t < 3; t++)
        for (unsigned id = 0; id < 256; id++) {
            int declared = (t == 0 && (id == 0x30 || id == 0x21 || id == 0x81)) ||
                           (t == 1 && (id == 0x01 || id == 0x10 || id == 0x80 || id == 0x82));
            assert(declared || bits[t][id] == 0u);
        }
}

static unsigned spi_u16le(uint32_t addr) {
    return switch_spi_byte(addr) | ((unsigned)switch_spi_byte(addr + 1u) << 8);
}

/* Decode the emulated SPI image the way SDL/dekuNukem hosts do. */
static void switch_spi(void) {
    assert(switch_spi_byte(0x6012u) == 0x03u); /* Pro Controller */
    assert(switch_spi_byte(0x601Bu) == 0x01u); /* colors present */
    /* IMU factory cal: zero origins, accel coeff 16384, gyro 13371. */
    for (unsigned axis = 0; axis < 3; axis++) {
        assert(spi_u16le(0x6020u + 2u * axis) == 0u);
        assert(spi_u16le(0x6026u + 2u * axis) == 16384u);
        assert(spi_u16le(0x602Cu + 2u * axis) == 0u);
        assert(spi_u16le(0x6032u + 2u * axis) == 13371u);
    }
    /* Stick factory cal: left max/center/min, right center/min/max,
     * centers 0x800, ranges 0x540, packed 12-bit X/Y pairs. */
    static const unsigned want[2][3] = {{0x540u, 0x800u, 0x540u}, {0x800u, 0x540u, 0x540u}};
    for (unsigned stick = 0; stick < 2; stick++)
        for (unsigned group = 0; group < 3; group++) {
            uint32_t a = 0x603Du + 9u * stick + 3u * group;
            unsigned x = switch_spi_byte(a) | ((switch_spi_byte(a + 1u) & 0x0Fu) << 8);
            unsigned y = (switch_spi_byte(a + 1u) >> 4) | (switch_spi_byte(a + 2u) << 4);
            assert(x == want[stick][group] && y == want[stick][group]);
        }
    /* Stick parameters: 12-bit deadzone field is the Pro 0x096. */
    for (unsigned stick = 0; stick < 2; stick++) {
        uint32_t a = stick ? 0x6098u : 0x6086u;
        unsigned dz = switch_spi_byte(a + 3u) | ((switch_spi_byte(a + 4u) & 0x0Fu) << 8);
        assert(dz == 0x096u);
    }
    /* User calibration banks stay erased so hosts use factory data. */
    assert(switch_spi_byte(0x8010u) == 0xFFu && switch_spi_byte(0x8026u) == 0xFFu);
    /* Shared byte masks the Assistant bit; USB battery keeps the level
     * and charging bit and sets the connection-info nibble. */
    assert(switch_shared_byte(0xFFu) == 0xBFu && switch_shared_byte(0x40u) == 0u);
    assert(switch_usb_battery_byte(0x90u) == 0x91u && switch_usb_battery_byte(0x60u) == 0x61u);
    assert(switch_regulated_voltage(0x80u) >= 0x0618u &&
           switch_regulated_voltage(0x80u) <= 0x0690u);
    assert(switch_regulated_voltage(0x00u) == 0x0528u);
}

int main(void) {
    pacer();
    battery();
    descriptors();
    switch_rumble();
    host_log();
    switch_descriptor();
    switch_spi();
    return 0;
}

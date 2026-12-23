/* Host tests for small firmware helpers: report pacing, low-battery alert,
 * the XUSB10 compatible-ID descriptor, gamepad polling intervals, the
 * host output-report log, the Switch Pro report descriptor and SPI
 * flash image, and the SDL-audit profile fixes (DualSense BT
 * framing/features, Xbox trigger rumble, XUSB control packets). */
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
#include "ds_feedback.h"
#include "led_control.h"

/* ds_feedback drives the motors through this; capture instead. */
static uint8_t stub_rumble_l, stub_rumble_r;
void bt_set_haptics(uint8_t left_pct, uint8_t right_pct) {
    stub_rumble_l = left_pct;
    stub_rumble_r = right_pct;
}
void bt_set_rumble(uint8_t left_pct, uint8_t right_pct) {
    stub_rumble_l = left_pct;
    stub_rumble_r = right_pct;
    g_rumble_l = left_pct;
    g_rumble_r = right_pct;
}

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
    /* SDL classic demix: identical blocks carry low motor in the low
     * band and high motor in the high band; they must land on separate
     * motors, not both at max(low, high). */
    const uint8_t low_only[8] = {0x74, 0x00, 0x3D, 0x72, 0x74, 0x00, 0x3D, 0x72};
    assert(switch_rumble_decode(low_only, &l, &r) && l == 100 && r == 0);
    const uint8_t high_only[8] = {0x74, 0xC8, 0x40, 0x40, 0x74, 0xC8, 0x40, 0x40};
    assert(switch_rumble_decode(high_only, &l, &r) && l == 0 && r == 100);
    /* Native stereo: pan preserved, bands combine energetically. */
    const uint8_t stereo[8] = {0x74, 0xC8, 0x3D, 0x72, 0x00, 0x02, 0x40, 0x40};
    assert(switch_rumble_decode(stereo, &l, &r) && l == 100 && r == 1);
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

static const uint8_t k_test_mac[6] = {0x66, 0x55, 0x44, 0x33, 0x22, 0x11};

static unsigned spi_u16le(uint32_t addr) {
    return switch_spi_byte(addr, k_test_mac) | ((unsigned)switch_spi_byte(addr + 1u, k_test_mac) << 8);
}

/* Decode the emulated SPI image the way SDL/dekuNukem hosts do. */
static void switch_spi(void) {
    /* Serial is XAW1 plus the low five MAC bytes as hex. */
    const char *want_serial = "XAW12233445566";
    for (unsigned i = 0; i < 14; i++)
        assert(switch_spi_byte(0x6000u + i, k_test_mac) == (uint8_t)want_serial[i]);
    assert(switch_spi_byte(0x600Eu, k_test_mac) == 0u && switch_spi_byte(0x600Fu, k_test_mac) == 0u);
    assert(switch_spi_byte(0x6012u, k_test_mac) == 0x03u); /* Pro Controller */
    assert(switch_spi_byte(0x601Bu, k_test_mac) == 0x01u); /* colors present */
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
            unsigned x = switch_spi_byte(a, k_test_mac) | ((switch_spi_byte(a + 1u, k_test_mac) & 0x0Fu) << 8);
            unsigned y = (switch_spi_byte(a + 1u, k_test_mac) >> 4) | (switch_spi_byte(a + 2u, k_test_mac) << 4);
            assert(x == want[stick][group] && y == want[stick][group]);
        }
    /* Stick parameters: 12-bit deadzone field is the Pro 0x096. */
    for (unsigned stick = 0; stick < 2; stick++) {
        uint32_t a = stick ? 0x6098u : 0x6086u;
        unsigned dz = switch_spi_byte(a + 3u, k_test_mac) | ((switch_spi_byte(a + 4u, k_test_mac) & 0x0Fu) << 8);
        assert(dz == 0x096u);
    }
    /* User calibration banks stay erased so hosts use factory data. */
    assert(switch_spi_byte(0x8010u, k_test_mac) == 0xFFu && switch_spi_byte(0x8026u, k_test_mac) == 0xFFu);
    /* Shared byte masks the Assistant bit; USB battery keeps the level
     * and charging bit and sets the connection-info nibble. */
    assert(switch_shared_byte(0xFFu) == 0xBFu && switch_shared_byte(0x40u) == 0u);
    assert(switch_usb_battery_byte(0x90u) == 0x91u && switch_usb_battery_byte(0x60u) == 0x61u);
    assert(switch_regulated_voltage(0x80u) >= 0x0618u &&
           switch_regulated_voltage(0x80u) <= 0x0690u);
    assert(switch_regulated_voltage(0x00u) == 0x0528u);
}

static void xbox_rumble(void) {
    uint8_t l, r;
    profile_bt_rumble_reset();
    /* Trigger-only update (enable bits 3+2) folds into the main motors. */
    const uint8_t trig[9] = {3, 0x0c, 80, 40, 0, 0, 0, 0, 0};
    assert(profile_bt_rumble(trig, 9, &l, &r) && l == 80 && r == 40);
    /* Main-only update must not clear the trigger magnitudes; the fold
     * is a soft-OR, so the trigger still adds over the grip. */
    const uint8_t main_only[9] = {3, 0x03, 0, 0, 30, 90, 0, 0, 0};
    assert(profile_bt_rumble(main_only, 9, &l, &r) && l == 86 && r == 94);
    /* A packet with no enable bits changes nothing. */
    const uint8_t none[9] = {3, 0, 0, 0, 0, 0, 0, 0, 0};
    assert(profile_bt_rumble(none, 9, &l, &r) && l == 86 && r == 94);
    /* Explicit zero with the enable bits set does stop that actuator. */
    const uint8_t stop_trig[9] = {3, 0x0c, 0, 0, 0, 0, 0, 0, 0};
    assert(profile_bt_rumble(stop_trig, 9, &l, &r) && l == 30 && r == 90);
    const uint8_t stop_all[9] = {3, 0x0f, 0, 0, 0, 0, 0, 0, 0};
    assert(profile_bt_rumble(stop_all, 9, &l, &r) && l == 0 && r == 0);
    /* Magnitudes clamp to 100; reset forgets state across links. */
    const uint8_t over[9] = {3, 0x08, 200, 0, 0, 0, 0, 0, 0};
    assert(profile_bt_rumble(over, 9, &l, &r) && l == 100 && r == 0);
    profile_bt_rumble_reset();
    assert(profile_bt_rumble(none, 9, &l, &r) && l == 0 && r == 0);
    assert(!profile_bt_rumble(trig, 8, &l, &r));
    /* XUSB guide LED and rumble-disable packets, incl. zero padding. */
    const uint8_t led[3] = {1, 3, 6};
    const uint8_t led_pad[8] = {1, 3, 6, 0, 0, 0, 0, 0};
    const uint8_t disable[3] = {2, 3, 0};
    const uint8_t rumble[8] = {0, 8, 0, 255, 128, 0, 0, 0};
    assert(profile_xusb_control(led, 3) == 1);
    assert(profile_xusb_control(led_pad, 8) == 1);
    assert(profile_xusb_control(disable, 3) == 2);
    assert(profile_xusb_control(rumble, 8) == 0);
    const uint8_t bad_tail[4] = {1, 3, 6, 1};
    assert(profile_xusb_control(bad_tail, 4) == 0);
    const uint8_t bad_disable[3] = {2, 3, 1};
    assert(profile_xusb_control(bad_disable, 3) == 0);
    /* Player-slot encodings per profile; animation/custom patterns
     * carry no slot and must not overwrite the assigned one. */
    assert(profile_player_from_ds_pad_lights(0x04) == 1);
    assert(profile_player_from_ds_pad_lights(0x0A) == 2);
    assert(profile_player_from_ds_pad_lights(0x15) == 3);
    assert(profile_player_from_ds_pad_lights(0x1B) == 4);
    assert(profile_player_from_ds_pad_lights(0x24) == 1); /* instant bit */
    assert(profile_player_from_ds_pad_lights(0x00) == 0);
    assert(profile_player_from_ds_pad_lights(0x1F) == 0xFF);
    assert(profile_player_from_xusb_led(0x06) == 1);
    assert(profile_player_from_xusb_led(0x07) == 2);
    assert(profile_player_from_xusb_led(0x09) == 4);
    assert(profile_player_from_xusb_led(0x00) == 0);
    assert(profile_player_from_xusb_led(0x0A) == 0xFF); /* rotate */
    assert(profile_player_from_switch_mask(0x01) == 1);
    assert(profile_player_from_switch_mask(0x03) == 2);
    assert(profile_player_from_switch_mask(0x07) == 3);
    assert(profile_player_from_switch_mask(0x0F) == 4);
    assert(profile_player_from_switch_mask(0xF1) == 1); /* flashing bits */
    assert(profile_player_from_switch_mask(0x05) == 0xFF);
    g_player_index = 2;
    profile_player_set(0xFF);
    assert(g_player_index == 2);
    profile_player_set(0);
    assert(g_player_index == 0);
    /* Unknown SOC is full, never 0%. */
    assert(profile_battery_percent(0xFFFF) == 100);
    assert(profile_battery_percent(0) == 0 && profile_battery_percent(57) == 57);
}

static void dualsense(void) {
    uint8_t pkt[78];
    /* SDL framing: [0x31][seq<<4|0x02][common]. Common[0] bit0 + motors,
     * common[2]=right, common[3]=left. */
    memset(pkt, 0, sizeof(pkt));
    pkt[0] = 0x31;
    pkt[1] = 0x02;
    pkt[2] = 0x01;
    pkt[4] = 255; /* right */
    pkt[5] = 128; /* left */
    ds_sign(0xa2, pkt, sizeof(pkt));
    assert(ds_output(pkt, sizeof(pkt)) == HOST_LOG_ACCEPTED_RUMBLE);
    assert(stub_rumble_l == 50 && stub_rumble_r == 100);
    /* Same with a sequence number in the high nibble. */
    pkt[1] = 0x72;
    ds_sign(0xa2, pkt, sizeof(pkt));
    assert(ds_output(pkt, sizeof(pkt)) == HOST_LOG_ACCEPTED_RUMBLE);
    assert(stub_rumble_l == 50 && stub_rumble_r == 100);
    /* Linux framing: [0x31][seq<<4][0x10][common]. */
    memset(pkt, 0, sizeof(pkt));
    pkt[0] = 0x31;
    pkt[1] = 0x30;
    pkt[2] = 0x10;
    pkt[3] = 0x01;
    pkt[5] = 0;   /* right */
    pkt[6] = 255; /* left */
    ds_sign(0xa2, pkt, sizeof(pkt));
    assert(ds_output(pkt, sizeof(pkt)) == HOST_LOG_ACCEPTED_RUMBLE);
    assert(stub_rumble_l == 100 && stub_rumble_r == 0);
    /* Unknown low nibble, and a bad CRC, are still rejected. */
    pkt[1] = 0x31;
    ds_sign(0xa2, pkt, sizeof(pkt));
    assert(ds_output(pkt, sizeof(pkt)) == HOST_LOG_REJECTED);
    pkt[1] = 0x02;
    assert(ds_output(pkt, sizeof(pkt)) == HOST_LOG_REJECTED); /* stale CRC */
    /* Player indicator: valid_flag1 bit4 + ucPadLights at common[43]
     * (pkt[45] in SDL framing). SDL assigns the slot on open and sends
     * exactly this; it used to be dropped on the floor. */
    memset(pkt, 0, sizeof(pkt));
    pkt[0] = 0x31;
    pkt[1] = 0x02;
    pkt[3] = 0x10; /* common[1]: player indicator valid */
    pkt[45] = 0x0A;
    ds_sign(0xa2, pkt, sizeof(pkt));
    assert(ds_output(pkt, sizeof(pkt)) == HOST_LOG_ACCEPTED);
    assert(ds_fb.player == 2 && g_player_index == 2);
    /* Release LEDs clears lightbar and player together. */
    pkt[3] = 0x08;
    ds_sign(0xa2, pkt, sizeof(pkt));
    assert(ds_output(pkt, sizeof(pkt)) == HOST_LOG_ACCEPTED);
    assert(ds_fb.player == 0 && g_player_index == 0 && !ds_fb.light);
    /* Feature reads enable enhanced BT for 0x05, 0x09 and 0x20 alike. */
    const uint8_t addr[6] = {1, 2, 3, 4, 5, 6};
    uint8_t feat[64];
    const uint8_t ids[3] = {5, 9, 0x20};
    for (unsigned i = 0; i < 3; ++i) {
        ds_fb.extended = 0;
        assert(ds_feature(ids[i], addr, feat) > 0);
        assert(ds_fb.extended == 1);
        assert(feat[0] == ids[i]);
    }
    /* Firmware version at offset 44: above SDL's enhanced-rumble floor
     * (0x0224) and above Sony's latest release (0x0641 in 2026), so
     * Steam never offers a DualSense firmware update. */
    assert(ds_feature(0x20, addr, feat) == 64);
    assert((feat[44] | (feat[45] << 8)) == PROFILE_REPORTED_FW_BCD);
    assert(PROFILE_REPORTED_FW_BCD > 0x0641);
    /* Battery status byte: level 0..10, state in the high nibble. */
    assert(ds_battery_status(0, 0) == 0x00);
    assert(ds_battery_status(55, 0) == 0x06);
    assert(ds_battery_status(55, 1) == 0x16);
    assert(ds_battery_status(100, 1) == 0x2a);
    assert(ds_battery_status(100, 0) == 0x0a);
    /* Full input report carries battery + connect at common 52/53. */
    pro_input_t in = {.lx = 2048, .ly = 2048, .rx = 2048, .ry = 2048};
    uint8_t report[78];
    ds_input_full(&in, report, ds_battery_status(55, 1), 0x08, 1000);
    assert(report[0] == 0x31 && report[2 + 52] == 0x16 && report[2 + 53] == 0x08);
    /* Accel Z rests at 1g (8192), X/Y and gyro at zero. */
    assert(report[2 + 25] == 0x00 && report[2 + 26] == 0x20);
    for (unsigned i = 15; i < 25; i++)
        assert(report[2 + i] == 0);
}

static void signature(void) {
    pro_input_t in = {.lx = 2048, .ly = 2048, .rx = 2048, .ry = 2048};
    uint8_t a[WIRELESS_SIGNATURE_SIZE], b[WIRELESS_SIGNATURE_SIZE];
    wireless_input_signature(&in, a);
    /* A 4-count stick move (invisible at the old >>4) changes the signature. */
    in.lx = 2052;
    wireless_input_signature(&in, b);
    assert(memcmp(a, b, sizeof(a)) != 0);
    /* Sub-step noise within the same >>2 bucket does not. */
    in.lx = 2051;
    wireless_input_signature(&in, b);
    in.lx = 2048;
    wireless_input_signature(&in, a);
    assert(memcmp(a, b, sizeof(a)) == 0);
    /* Full deflection differs from centre in the high byte too. */
    in.ry = 4095;
    wireless_input_signature(&in, b);
    assert(memcmp(a, b, sizeof(a)) != 0);
}

static void rumble_adapt(void) {
    /* VCA sqrt curve: quiet DualSense amplitudes stay felt on ERM. */
    assert(rumble_curve_vca(0) == 0 && rumble_curve_vca(100) == 100);
    assert(rumble_curve_vca(10) == 31 && rumble_curve_vca(25) == 50);
    assert(rumble_curve_vca(50) == 70);
    /* Energy mix and soft-OR saturation. */
    assert(rumble_mix_energy(50, 50, 100) == 70);
    assert(rumble_mix_energy(100, 100, 80) == 100);
    assert(rumble_mix_energy(0, 1, 80) == 1);
    assert(rumble_soft_or(0, 80) == 80 && rumble_soft_or(90, 40) == 94);
    /* Envelope: onset kick, settle, no re-kick on refresh. */
    rumble_env_t e = {0};
    assert(rumble_env_set(&e, 20, 0) == 65);          /* kick past stiction */
    assert(rumble_env_set(&e, 20, 5000) == 65);       /* refresh: same kick */
    assert(rumble_env_poll(&e, 10000) == 0xFF);       /* kick still running */
    assert(rumble_env_poll(&e, 40000) == 20);         /* settled to target */
    /* Sharp attack overshoots briefly; gentle change does not. */
    assert(rumble_env_set(&e, 80, 50000) == 100);
    assert(rumble_env_poll(&e, 70000) == 80);
    assert(rumble_env_set(&e, 70, 80000) == 70);
    /* Sustained effect stops immediately. */
    assert(rumble_env_set(&e, 0, 200000) == 0);
    /* Isolated short pulse stretches to the minimum on-time. */
    assert(rumble_env_set(&e, 60, 300000) == 100);
    assert(rumble_env_set(&e, 0, 310000) == 100);     /* held, not cut */
    assert(rumble_env_poll(&e, 335000) == 0xFF);
    assert(rumble_env_poll(&e, 341000) == 0);
    /* Reset forgets everything. */
    rumble_env_set(&e, 50, 400000);
    rumble_env_reset(&e);
    assert(e.target == 0 && e.output == 0 && rumble_env_poll(&e, 500000) == 0xFF);
}

static void led_patterns(void) {
    uint8_t orange, white;
    /* Pattern 0 leaves the status light alone. */
    assert(!led_pattern(LED_PATTERN_STATUS, 0, &orange, &white));
    assert(led_pattern(LED_PATTERN_SOLID_WHITE, 0, &orange, &white) && white == 255 && !orange);
    assert(led_pattern(LED_PATTERN_SOLID_ORANGE, 0, &orange, &white) && orange == 255 && !white);
    assert(led_pattern(LED_PATTERN_OFF, 123456, &orange, &white) && !orange && !white);
    /* Breathing: dark at the period edges, bright in the middle. */
    assert(led_pattern(LED_PATTERN_BREATHE_WHITE, 0, &orange, &white) && white == 0);
    assert(led_pattern(LED_PATTERN_BREATHE_WHITE, 2000000, &orange, &white) && white >= 248);
    assert(led_pattern(LED_PATTERN_BREATHE_ORANGE, 1000000, &orange, &white) && orange >= 120 &&
           orange <= 136 && !white);
    assert(led_pattern(LED_PATTERN_BLINK_WHITE, 0, &orange, &white) && white == 255);
    assert(led_pattern(LED_PATTERN_BLINK_WHITE, 500000, &orange, &white) && white == 0);

    /* Charging: REG08 CHG_STAT 2 (fast charge) + VBUS, pulse peak by SOC. */
    uint8_t charging = (uint8_t)((2u << 3) | 4u);
    assert(led_charge_indication(charging, 50, 1000000, 1, &orange, &white));
    assert(orange > 100 && !white); /* pulse peak at half charge */
    uint8_t low_peak;
    assert(led_charge_indication(charging, 10, 1000000, 1, &low_peak, &white));
    assert(low_peak < orange); /* emptier battery, dimmer peak */
    assert(led_charge_indication(charging, 50, 0, 1, &orange, &white) && orange == 16);
    /* Full on VBUS: steady white, no pulse. */
    uint8_t full = (uint8_t)((3u << 3) | 4u);
    assert(led_charge_indication(full, 100, 0, 1, &orange, &white) && white == 180 && !orange);
    assert(led_charge_indication(full, 100, 777777, 1, &orange, &white) && white == 180);
    assert(led_charge_indication(charging, 100, 0, 1, &orange, &white) && white == 180);
    /* Low battery off the charger blinks; the option gates it. */
    assert(led_charge_indication(0, 10, 0, 1, &orange, &white) && orange == 255);
    assert(led_charge_indication(0, 10, 500000, 1, &orange, &white) && orange == 0);
    assert(!led_charge_indication(0, 10, 0, 0, &orange, &white));
    assert(!led_charge_indication(0, 80, 0, 1, &orange, &white));
    assert(!led_charge_indication(0xFF, 10, 0, 1, &orange, &white)); /* unread */
    /* VBUS without charging: steady level by charge. */
    assert(led_charge_indication(4, 50, 0, 1, &orange, &white) && orange == 112 && !white);
}

static void led_and_buttons(void) {
    led_phase_t ph = {0};
    assert(led_phase(&ph, 0, 150000) == 0);
    assert(led_phase(&ph, 100000, 150000) == 0);
    assert(led_phase(&ph, 150000, 150000) == 1);
    assert(led_phase(&ph, 299999, 150000) == 1);
    assert(led_phase(&ph, 300000, 150000) == 0);
    assert(led_phase(&ph, 10000000, 150000) == 0); /* resync after a gap */
    button_debounce_t db = {0};
    const uint32_t raw[] = {0, 1, 0, 1, 1, 1, 0, 0};
    const uint32_t want[] = {0, 0, 0, 0, 1, 1, 1, 0};
    for (unsigned i = 0; i < sizeof(raw) / sizeof(raw[0]); i++)
        assert(button_debounce(&db, raw[i]) == want[i]);
}

int main(void) {
    pacer();
    led_patterns();
    battery();
    descriptors();
    switch_rumble();
    host_log();
    switch_descriptor();
    switch_spi();
    xbox_rumble();
    dualsense();
    signature();
    rumble_adapt();
    led_and_buttons();
    return 0;
}

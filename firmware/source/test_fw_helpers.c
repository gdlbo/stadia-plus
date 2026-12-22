/* Host tests for small firmware helpers: report pacing, low-battery alert,
 * the XUSB10 compatible-ID descriptor and gamepad polling intervals. */
#include <assert.h>
#include <stdint.h>
#include <string.h>
#include "controller_profile.h"
#include "usb_profile_desc.h"
#include "report_pacer.h"
#include "battery_alert.h"
#include "switch_rumble.h"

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

int main(void) {
    pacer();
    battery();
    descriptors();
    switch_rumble();
    return 0;
}

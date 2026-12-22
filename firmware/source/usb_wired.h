#pragma once
#include "host_log.h"
#include "ble_stock_report.h"
#include "stadia_hid_descriptor.h"
#include "hid_config.h"
#include "switch_pro.h"
#include "usb_cdc_off_desc.h"
/* A16+ composite USB map: CDC 0/1, gamepad interface 2, optional UAC1 AC/AS
 * interfaces 3/4. The AudioStreaming alternate setting owns the shared SAI/WM8904. */
static int wired_xbox(void) {
    return g_controller_profile == PROFILE_STADIA_BLE && g_xbox_ble;
}
static unsigned wired_channels(void) {
    return g_controller_profile == PROFILE_SWITCH ? 0 : g_controller_profile == PROFILE_DS ? 4 : 2;
}
/* Interface numbers depend on whether the CDC console is enumerated
 * (diagnostic image, or debug mode on a production image). */
static unsigned wired_cfg_ifnum(void) {
    return usb_no_cdc() ? (wired_channels() ? 3u : 1u) : (wired_channels() ? 5u : 3u);
}
static unsigned wired_hid_ifnum(void) {
    return usb_no_cdc() ? 0u : 2u;
}
static unsigned wired_audio_as_ifnum(void) {
    return usb_no_cdc() ? 2u : 4u;
}
/* Genuine 203-byte Pro Controller report descriptor (switch_pro.h):
 * usage Joystick, real buttons/axes/hat in report 0x30, and vendor
 * reports 0x21/0x81 in, 0x01/0x10/0x80/0x82 out, all 64 bytes with ID.
 * The synthetic 55-byte vendor-only map this replaces declared no
 * buttons or axes and no 0x82, so a host validating the collection
 * against a Pro Controller saw a device that could not be one. */
static const uint8_t wired_ds_map[] = {
    5,    1,    9,    5,    0xa1, 1,    0x85, 1,    0x15, 0,    0x26, 255,  0,    0x75, 8,
    0x95, 6,    9,    0x30, 9,    0x31, 9,    0x32, 9,    0x35, 9,    0x33, 9,    0x34, 0x81,
    2,    6,    0,    0xff, 9,    1,    0x95, 1,    0x81, 2,    5,    1,    9,    0x39, 0x25,
    7,    0x75, 4,    0x81, 0x42, 5,    9,    0x19, 1,    0x29, 15,   0x25, 1,    0x75, 1,
    0x95, 15,   0x81, 2,    0x95, 5,    0x81, 3,    6,    0,    0xff, 0x75, 8,    0x26, 255,
    0,    9,    2,    0x95, 53,   0x81, 2,    0x85, 2,    9,    3,    0x95, 47,   0x91, 2,
    0x85, 5,    9,    5,    0x95, 40,   0xb1, 2,    0x85, 9,    9,    9,    0x95, 19,   0xb1,
    2,    0x85, 0x20, 9,    0x20, 0x95, 63,   0xb1, 2,    0xc0};
/* The A17 Stadia case intentionally shares the BLE stock-compatible USB map:
 * USB identity, descriptor, report size and analog+digital trigger bits match. */
static const uint8_t *wired_map(unsigned *n) {
#define MAP(a)                                                                                     \
    do {                                                                                           \
        *n = sizeof(a);                                                                            \
        return a;                                                                                  \
    } while (0)
    switch (g_controller_profile) {
    case PROFILE_SWITCH:
        MAP(k_switch_pro_report_desc);
    case PROFILE_DS:
        MAP(wired_ds_map);
    case PROFILE_STADIA:
#if !STADIA_A17
        MAP(k_stadia_hid_desc);
#endif
        /* Same physical pad on USB regardless of wireless transport. */
    default:
        MAP(k_ble_stock_report_map);
    }
#undef MAP
}
static void wired_hid_desc(uint8_t *d) {
    unsigned n;
    wired_map(&n);
    const uint8_t h[] = {9, 0x21, 0x11, 1, 0, 1, 0x22, n, n >> 8};
    for (unsigned i = 0; i < 9; i++)
        d[i] = h[i];
}
static unsigned wired_config(uint8_t *out, unsigned cap, int hs, int other) {
    if (usb_no_cdc()) {
        uint8_t gh[9];
        if (!wired_xbox())
            wired_hid_desc(gh);
        return usb_cdc_off_config(out, cap, wired_xbox(), wired_channels(), gh, k_cfg_hid_desc, hs,
                                  other);
    }
    unsigned ch = wired_channels(), base = wired_xbox() ? 115 : 107;
    const uint8_t audio[] = {8,
                             11,
                             3,
                             2,
                             1,
                             0,
                             0,
                             0,
                             9,
                             4,
                             3,
                             0,
                             0,
                             1,
                             1,
                             0,
                             0,
                             9,
                             0x24,
                             1,
                             0,
                             1,
                             30,
                             0,
                             1,
                             4,
                             12,
                             0x24,
                             2,
                             1,
                             1,
                             1,
                             0,
                             ch,
                             ch == 4 ? 0x33 : 3,
                             0,
                             0,
                             0,
                             9,
                             0x24,
                             3,
                             2,
                             2,
                             3,
                             0,
                             1,
                             0,
                             9,
                             4,
                             4,
                             0,
                             0,
                             1,
                             2,
                             0,
                             0,
                             9,
                             4,
                             4,
                             1,
                             1,
                             1,
                             2,
                             0,
                             0,
                             7,
                             0x24,
                             1,
                             1,
                             1,
                             1,
                             0,
                             11,
                             0x24,
                             2,
                             1,
                             ch,
                             2,
                             16,
                             1,
                             0x80,
                             0xbb,
                             0,
                             9,
                             5,
                             4,
                             9,
                             (uint8_t)(96 * ch),
                             (96 * ch) >> 8,
                             (hs != other) ? 4 : 1,
                             0,
                             0,
                             7,
                             0x25,
                             1,
                             0,
                             0,
                             0,
                             0};
    unsigned len = base + (ch ? sizeof(audio) : 0);
    if (cap < len)
        return 0;
    usb_profile_config(out, cap, g_controller_profile, hs, other);
    if (!wired_xbox()) {
        /* Without DS_PC, usb_profile_config copies k_cfg_desc (67 B, no
         * CDC IAD) but the gamepad interface is written at offset 75 to
         * match the Xbox layout: bytes 67..74 were an uninitialised
         * 8-byte hole in the configuration descriptor. Emit the same CDC
         * IAD the Xbox descriptor carries. With DS_PC the source is
         * already the Xbox descriptor (IAD at offset 9, CDC bulk IN at
         * 67), so leave those bytes alone. */
        if (!usb_has_xusb(g_controller_profile)) {
            static const uint8_t iad[8] = {8, 0x0b, 0, 2, 2, 2, 1, 0};
            for (unsigned i = 0; i < 8; i++)
                out[67 + i] = iad[i];
        }
        unsigned p = 75;
        const uint8_t hid[] = {9, 4, 2, 0, 2, 3, 0, 0, 0};
        for (unsigned i = 0; i < 9; i++)
            out[p++] = hid[i];
        wired_hid_desc(out + p);
        p += 9;
        for (unsigned i = 0; i < 2; i++) {
            const uint8_t ep[] = {7, 5, i ? 3 : 0x83, 3, 64, 0, usb_in_interval(hs != other)};
            for (unsigned j = 0; j < 7; j++)
                out[p++] = ep[j];
        }
    }
    if (ch)
        for (unsigned i = 0; i < sizeof(audio); i++)
            out[base + i] = audio[i];
    /* Vendor HID configuration interface (feature report 0x10 over EP0).
     * Interface number 3 without audio, 5 with the two UAC1 interfaces. */
    {
        unsigned cfgif = ch ? 5u : 3u;
        const uint8_t ifd[9] = {9, 4, (uint8_t)cfgif, 0, 1, 3, 0, 0, 0};
        /* MPS 9: input report 0x11 is 8 bytes plus its report ID. */
        const uint8_t epd[7] = {7, 5, 0x85, 3, 9, 0, 10};
        for (unsigned i = 0; i < 9; i++)
            out[len++] = ifd[i];
        for (unsigned i = 0; i < 9; i++)
            out[len++] = k_cfg_hid_desc[i];
        for (unsigned i = 0; i < 7; i++)
            out[len++] = epd[i];
    }
    out[2] = len;
    out[3] = len >> 8;
    out[4] = (ch ? 5u : 3u) + 1u;
    return len;
}
static pro_input_t wired_state;
static uint8_t wired_seq, wired_sw_mode, wired_sw_led;
/* Subcommand/proprietary replies queue: hosts may send several output
 * reports back to back (e.g. report mode + vibration enable) before the
 * next interrupt IN slot; a single slot silently dropped all but the last
 * reply, which can stall host init (SDL/Chromium) before rumble starts. */
static uint8_t wired_reply_queue[4][64], wired_reply_head, wired_reply_count;
static void wired_reply_clear(void) {
    wired_reply_head = wired_reply_count = 0;
}
static void wired_reply_push(const uint8_t *p, unsigned n) {
    if (wired_reply_count >= 4)
        return;
    uint8_t *dst = wired_reply_queue[(wired_reply_head + wired_reply_count) & 3u];
    for (unsigned i = 0; i < 64; i++)
        dst[i] = i < n ? p[i] : 0;
    wired_reply_count++;
}
static unsigned wired_reply_pop(uint8_t *out) {
    if (!wired_reply_count)
        return 0;
    for (unsigned i = 0; i < 64; i++)
        out[i] = wired_reply_queue[wired_reply_head][i];
    wired_reply_head = (uint8_t)((wired_reply_head + 1u) & 3u);
    wired_reply_count--;
    return 64;
}
/* Vibration defaults to enabled, matching the Bluetooth path
 * (g_bt.rumble_enabled = 1 on link reset) and a real Pro Controller.
 * Starting at 0 made wired Switch rumble dead for hosts that never send
 * subcommand 0x48 (e.g. WebHID pages that only set report mode). */
static uint8_t wired_sw_enabled = 1u;
static uint32_t wired_in_count; /* wired_out_count/wired_bad: host_log.h */
static uint8_t wired_last_id, wired_last_len;
/* USB report encoder is separate from Classic HIDP/LE HOGP encoders; never put
 * Bluetooth framing bytes (A1/A2) on the USB interrupt endpoints. */
static unsigned wired_input(uint8_t *p) {
    const pro_input_t *in = &wired_state;
    if (wired_xbox()) {
        profile_xusb_input(in, p);
        return 20;
    }
#if !STADIA_A17
    if (g_controller_profile == PROFILE_STADIA) {
        profile_stadia_input(in, p);
        return 11;
    }
#endif
    if (g_controller_profile == PROFILE_STADIA_BLE || g_controller_profile == PROFILE_STADIA) {
        p[0] = 3;
        ble_stock_input(in, p + 1);
        return 11;
    }
    for (unsigned i = 0; i < 64; i++)
        p[i] = 0;
    if (g_controller_profile == PROFILE_DS) {
        uint8_t s[18];
        profile_bt_input_frame(in, s);
        p[0] = 1;
        for (unsigned i = 0; i < 4; i++)
            p[1 + i] = s[2 + i];
        p[5] = s[9];
        p[6] = s[10];
        p[7] = wired_seq++;
        p[8] = s[6];
        p[9] = s[7];
        p[10] = s[8];
        p[27] = 0x20; /* accel Z 1g, as in ds_input_full */
        p[33] = p[37] = 0x80;
        /* Charging while on USB (complete at 100%), connect byte says USB.
         * This used to hardcode "complete" at any level with connect 0. */
        p[53] = ds_battery_status(ble_battery(), 1);
        p[54] = 0x08;
        uint32_t t = ble_clock() * 3u;
        for (unsigned i = 0; i < 4; i++)
            p[28 + i] = t >> (8 * i);
    } else {
        p[0] = 0x30;
        p[1] = wired_seq++;
        p[2] = switch_usb_battery_byte(g_bt.battery_byte);
        p[3] = in->btn_right;
        p[4] = switch_shared_byte(in->btn_shared);
        p[5] = in->btn_left;
        hid_pack_sticks(p + 6, in);
        p[12] = 8;
    }
    return 64;
}
/* Proprietary 0x81 identify reply for output report 0x80 subtype 1
 * (also served on GET_REPORT 0x81). The MAC goes out in bd_addr order,
 * i.e. reversed against the canonical Bluetooth MAC that subcommand
 * 0x02 returns big-endian: that is what a genuine Pro Controller sends
 * over USB, and SDL reverses it back before comparing, so the USB and
 * Bluetooth identities match. Do not "fix" the order here. */
static void wired_switch_identify(uint8_t *reply) {
    for (unsigned i = 0; i < 64; i++)
        reply[i] = 0;
    reply[0] = 0x81;
    reply[1] = 1;
    reply[3] = 3; /* Pro Controller */
    for (unsigned i = 0; i < 6; i++)
        reply[4 + i] = g_bt.bd_addr[i];
}
/* Class-specific output reports return motor percentages, then share the same
 * hardware haptics driver. USB host padding is handled only for known formats.
 * Returns a HOST_LOG_* result. */
static int wired_output_apply(const uint8_t *p, unsigned n) {
    uint8_t l, r;
    if (!n || n > 64)
        return HOST_LOG_REJECTED;
#if STADIA_A17
    /* Accept host buffers padded to endpoint size without interpreting
     * a different report ID or a truncated effect as a motor command. */
    if (wired_xbox() && n >= 8)
        n = 8;
    else if ((g_controller_profile == PROFILE_STADIA ||
              g_controller_profile == PROFILE_STADIA_BLE) &&
             !wired_xbox() && p[0] == 5 && n >= 5)
        n = 5;
#endif
    if (wired_xbox()) {
        int control = profile_xusb_control(p, n);
        if (control == 1) {
            /* Guide LED mode carries the host-assigned player slot
             * (0x06..0x09); there is no LED ring, but the slot is shown
             * by blinking the status LED like the other profiles. */
            profile_player_set(profile_player_from_xusb_led(p[2]));
            return HOST_LOG_ACCEPTED;
        }
        if (control == 2) {
            /* Rumble-disable: stop the motors, but do not latch a disable
             * -- a later rumble packet from the same host must still work. */
            bt_set_rumble(0u, 0u);
            return HOST_LOG_ACCEPTED;
        }
        if (!profile_xusb_rumble(p, n, &l, &r))
            return HOST_LOG_REJECTED;
    } else if (g_controller_profile == PROFILE_DS) {
        if (n < 48 || p[0] != 2)
            return HOST_LOG_REJECTED;
        const uint8_t *c = p + 1;
        ds_apply_lights(c);
        if (!(c[0] & 1) && !(c[38] & 4) && (c[0] || c[1] || c[38]))
            return HOST_LOG_ACCEPTED; /* light/trigger update, no motor command */
        l = c[3] * 100u / 255;
        r = c[2] * 100u / 255;
        ds_fb.motors++;
    } else if (g_controller_profile == PROFILE_SWITCH) {
        unsigned skip = switch_output_skip(p, n);
        p += skip;
        n -= skip;
        wired_last_id = p[0];
        wired_last_len = (uint8_t)n;
        if (p[0] == 0x80 && n >= 2) {
            uint8_t reply[64];
            if (p[1] == 1) {
                wired_switch_identify(reply);
            } else {
                for (unsigned i = 0; i < 64; i++)
                    reply[i] = 0;
                reply[0] = 0x81;
                reply[1] = p[1];
            }
            wired_reply_push(reply, 64);
            return HOST_LOG_ACCEPTED;
        }
        if (p[0] == 0x82) {
            /* Declared in the genuine descriptor; no command we act on,
             * but accepting beats stalling the host's EP0/OUT pipe. */
            return HOST_LOG_ACCEPTED;
        }
        /* id + rumble, no packet-number byte. Accept the report padded
         * to the declared 64 bytes too: Windows hidapi pads output
         * reports to the descriptor size, and routing a padded 0x10
         * through the Bluetooth framing below would decode the rumble
         * shifted by one byte. */
        if ((p[0] == 0x10 && n >= 9) || (p[0] == 0x11 && n == 9)) {
            uint8_t l, r;
            switch_rumble_decode(p + 1, &l, &r);
            bt_set_rumble(wired_sw_enabled ? l : 0u, wired_sw_enabled ? r : 0u);
            return host_log_result_motor();
        }
        if (n < 10 || (p[0] != 1 && !switch_output_is_rumble_only(p[0])))
            return HOST_LOG_REJECTED;
        uint8_t frame[65] = {0xa2};
        for (unsigned i = 0; i < n; i++)
            frame[1 + i] = p[i];
        uint8_t e = g_bt.rumble_enabled, m = g_bt.report_mode, a = g_bt.player_leds, t = g_bt.timer;
        g_bt.rumble_enabled = wired_sw_enabled;
        g_bt.report_mode = wired_sw_mode;
        g_bt.player_leds = wired_sw_led;
        /* One timer for the wired 0x30 stream and the 0x21 replies:
         * seed the handler with wired_seq and keep whatever it
         * consumed, so a reply never reuses or jumps the sequence the
         * host is tracking from the input reports. */
        g_bt.timer = wired_seq;
        wired_switch_dispatch = 1;
        int result = hid_handle_output(frame, n + 1, &wired_state);
        wired_switch_dispatch = 0;
        wired_seq = g_bt.timer;
        wired_sw_enabled = g_bt.rumble_enabled;
        wired_sw_mode = g_bt.report_mode;
        wired_sw_led = g_bt.player_leds;
        g_bt.rumble_enabled = e;
        g_bt.report_mode = m;
        g_bt.player_leds = a;
        g_bt.timer = t;
        return result;
    } else if (!profile_stadia_rumble(p, n, &l, &r))
        return HOST_LOG_REJECTED;
    bt_set_rumble(l, r);
    return host_log_result_motor();
}
/* Log every wired host output report as the host sent it (before the
 * padding/placeholder handling above), with the motor state it left.
 * Returns nonzero when the packet was accepted. */
static int wired_output(const uint8_t *p, unsigned n, uint8_t transport) {
    int result = wired_output_apply(p, n);
    host_log_add(transport, wired_xbox() ? PROFILE_XBOX : g_controller_profile,
                 (uint8_t)result, p, n);
    return result != HOST_LOG_REJECTED;
}
static void wired_switch_reply(const uint8_t *p) {
    wired_reply_push(p, 49);
}

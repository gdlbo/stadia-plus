#pragma once
#include <stdint.h>
#include <stddef.h>
#include "rumble_adapt.h"

/* RAM-only profiles. No NOR writes, provisioning changes or eFuse operations. */
#ifndef STADIA_TRIMODE
#define STADIA_TRIMODE 0
#endif
#ifndef STADIA_XBOX_AUDIO_PROBE
#define STADIA_XBOX_AUDIO_PROBE 0
#endif
#ifndef STADIA_XBOX_AUDIO_TONE
#define STADIA_XBOX_AUDIO_TONE 0
#endif
#ifndef STADIA_XBOX_A2DP
#define STADIA_XBOX_A2DP 0
#endif
#ifndef STADIA_JACK_AUDIO
#define STADIA_JACK_AUDIO 0
#endif
#ifndef STADIA_JACK_ROUTE
#define STADIA_JACK_ROUTE 0
#endif
#ifndef STADIA_START_RECONNECT
#define STADIA_START_RECONNECT 0
#endif
#ifndef STADIA_BLE_PROFILE
#define STADIA_BLE_PROFILE 0
#endif
#ifndef STADIA_BLE_STOCK_REPORT
#define STADIA_BLE_STOCK_REPORT 0
#endif
#ifndef STADIA_BLE_SC
#define STADIA_BLE_SC 0
#endif
#ifndef STADIA_BLE_RECONNECT_FIX
#define STADIA_BLE_RECONNECT_FIX 0
#endif
#ifndef STADIA_ASSISTANT_BRIGHTNESS
#define STADIA_ASSISTANT_BRIGHTNESS 0
#endif
#ifndef STADIA_DS_PC
#define STADIA_DS_PC 0
#endif
#ifndef STADIA_A15
#define STADIA_A15 0
#endif
#ifndef STADIA_PRODUCTION_NO_CDC
#define STADIA_PRODUCTION_NO_CDC 0
#endif
/* Global options persisted in NVM (op 0x2A/0x2B). Debug mode brings the CDC
 * diagnostic console back on a production image without reflashing: the USB
 * layout is chosen at enumeration time from this flag. */
#define STADIA_OPT_BATTERY_ALERT 1u
#define STADIA_OPT_DEBUG 2u
/* Tournament lock: profile switching, tuning writes, calibration, turbo,
 * macros, audio-to-rumble and options changes are refused until the lock
 * chord is held again. Persisted with the other options so it survives
 * power off. */
#define STADIA_OPT_TOURNAMENT_LOCK 4u
/* Audio-to-rumble: USB headphone audio drives the motors while the host
 * sends no rumble of its own (see audio_rumble.h). The tournament lock
 * above silences it without clearing the option. */
#define STADIA_OPT_AUDIO_RUMBLE 8u
#define STADIA_OPTIONS_MASK 15u
static uint8_t g_options = STADIA_OPT_BATTERY_ALERT;
/* Tournament lock: while set, profile switching, tuning writes,
 * calibration, turbo, macro playback/edits, audio-to-rumble and options
 * changes are refused or silenced (config status 8 for writes). Reads
 * stay open; the lock chord on the pad is the way back out. */
#define HID_CFG_STATUS_LOCKED 8u
static int tournament_locked(void) {
    return (g_options & STADIA_OPT_TOURNAMENT_LOCK) != 0u;
}
static uint8_t g_usb_layout_no_cdc;
/* Player slot the host assigned (1..4), 0 = not assigned yet. The index
 * itself is always the host's choice (SDL/Steam/browser slot order); the
 * firmware only receives it back as a player-LED command, in a different
 * encoding per profile, and shows it by blinking the status LED that
 * many times. Reset on every new host session. */
static uint8_t g_player_index;
static int usb_no_cdc(void) {
    return g_usb_layout_no_cdc;
}
enum { PROFILE_DS = 4u };
static int profile_has_audio(uint8_t profile) {
    return profile == 1u ||
           (STADIA_JACK_AUDIO && (profile == 2u || (STADIA_DS_PC && profile == PROFILE_DS)));
}
#if STADIA_XBOX_A2DP
#define AUDIO_RAM __attribute__((section(".audio_buffers"), aligned(32)))
#else
#define AUDIO_RAM
#endif
#if STADIA_XBOX_AUDIO_TONE && !STADIA_XBOX_AUDIO_PROBE
#error "Local audio tone requires the separately opted-in audio probe build"
#endif
/* PROFILE_XBOX is retained as the selector's Xbox token; A15+ redirects it to
 * PROFILE_STADIA_BLE with g_xbox_ble set. Xbox Classic is not selectable. */
enum {
    PROFILE_SWITCH = 0u,
    PROFILE_XBOX = 1u,
    PROFILE_STADIA = 2u,
    PROFILE_STADIA_BLE = 3u,
    PROFILE_COUNT = STADIA_DS_PC ? 5u
    : STADIA_BLE_PROFILE         ? 4u
                                 : (STADIA_TRIMODE ? 3u : 2u)
};
/* Test trimode images start in the original Microsoft-ID Xbox profile.
 * Legacy dualmode/PC builds keep their existing Switch startup behavior. */
static uint8_t g_controller_profile = STADIA_A15 ? PROFILE_STADIA
                                      : (STADIA_TRIMODE || STADIA_XBOX_AUDIO_PROBE)
                                          ? PROFILE_XBOX
                                          : PROFILE_SWITCH;
/* Firmware version reported to hosts in the emulated profiles, as BCD
 * 99.99: the
 * highest value the BCD fields can carry, so no host ever offers a
 * "firmware update" for an emulated pad (Steam compares the DualSense
 * feature-report version against Sony's latest, 0x0641 in 2026, and
 * prompted at our old 0x0224; Xbox's latest is 5.23.6, Switch Pro's
 * device-info version is in the 4.x range). SDL's only version gate is
 * DualSense enhanced rumble at >= 0x0224, which this clears. The one
 * deliberate exception is USB bcdDevice (0x0316 in usb_cdc.h): it is
 * part of the SDL joystick GUID, so raising it would churn every
 * user's Steam configs/mappings, and no update prompt reads it --
 * wired Xbox uses a non-retail PID with no GIP update path, and the
 * DualSense prompt comes from the feature report below. */
#define PROFILE_REPORTED_FW_BCD 0x9999u
/* The native Stadia profiles are the exception: they report what Google's
 * final Bluetooth firmware (bruce build 337784, the last official release)
 * reports as its product version, BCD 1.00 -- BlueZ shows a stock pad as
 * modalias usb:v18D1p9400d0100 / version=0x100. There is no Stadia update
 * channel left to prompt from, so the honest stock value is safe. */
#define STADIA_REPORTED_FW_BCD 0x0100u
#if STADIA_XBOX_BLE
static uint8_t g_xbox_ble, g_request_xbox_ble;
#else
#define g_xbox_ble 0
#endif
#include "host_slots.h"
/* Host slot of a profile's radio identity: BLE identities select by
 * g_xbox_ble, Classic profiles by profile index. */
static uint8_t host_slot_for_profile(uint8_t profile) {
    if (profile == PROFILE_STADIA_BLE)
        return host_slot_clamp(g_host_slot_ble[g_xbox_ble ? 1u : 0u]);
    return host_slot_clamp(g_host_slot_classic[profile < HOST_CLASSIC_CONTEXTS ? profile : 0u]);
}
static uint8_t host_current_slot(void) {
    return host_slot_for_profile(g_controller_profile);
}

/* The desktop protocol uses the profile list shown to the user. On A15 and
 * newer, the Xbox entry is a selector for the Xbox-shaped BLE identity, while
 * PROFILE_STADIA_BLE selects the same transport with the Stadia identity. */
static uint8_t profile_config_target(uint8_t requested) {
#if STADIA_XBOX_BLE && STADIA_A15
    g_request_xbox_ble = requested == PROFILE_XBOX;
    if (requested == PROFILE_XBOX) {
        return PROFILE_STADIA_BLE;
    }
    if (requested == PROFILE_STADIA_BLE) {
        return PROFILE_STADIA_BLE;
    }
#endif
    return requested;
}

#ifndef STADIA_PC_GENERIC
#define STADIA_PC_GENERIC 0
#endif
#if STADIA_PC_GENERIC
/* pid.codes 1209:0001 is for PRIVATE TESTING ONLY, not a unique product ID.
 * Do not ship, sell or redistribute devices with this identifier. Keeping a
 * generic ID/name avoids selecting an Xbox-specific backend for Classic HID. */
#define PROFILE_BT_VENDOR 0x1209u
#define PROFILE_BT_PRODUCT 0x0001u
#define PROFILE_BT_NAME "Stadia PC Gamepad"
#define PROFILE_BT_ADDR_MASK 0x40u
#else
#define PROFILE_BT_VENDOR 0x045eu
#define PROFILE_BT_PRODUCT 0x0b13u
#define PROFILE_BT_NAME "Stadia Xbox"
#define PROFILE_BT_ADDR_MASK 0x80u
#endif

#ifndef XBOX_STICK_SPAN
#define XBOX_STICK_SPAN 1344
#endif
#ifndef XBOX_TRIGGER_SPAN
#define XBOX_TRIGGER_SPAN 1100u
#endif
_Static_assert(XBOX_STICK_SPAN > 0 && XBOX_STICK_SPAN <= 2048, "stick span range");
_Static_assert(XBOX_TRIGGER_SPAN > 40u && XBOX_TRIGGER_SPAN <= 4095u, "trigger span range");

typedef struct {
    uint8_t btn_right;       /* bit0 Y, 1 X, 2 B, 3 A, 6 RB, 7 RT digital */
    uint8_t btn_shared;      /* bit0 View, 1 Menu, 2 R3, 3 L3, 4 Guide, 5 Share, 6 Assistant */
    uint8_t btn_left;        /* bit0 Down, 1 Up, 2 Right, 3 Left, 6 LB, 7 LT digital */
    uint16_t lx, ly, rx, ry; /* centered 12-bit values; positive Y means up */
    uint16_t lt, rt;         /* independent analog triggers, 0..1023 */
} pro_input_t;

/* Physical small buttons: left Options (...) is GPIO2_12, right Menu is
 * GPIO2_13. Canonical bit0=Select/View/Minus; bit1=Start/Menu/Plus.
 * All protocol encoders consume this same mapping. */
static uint8_t profile_menu_buttons(uint32_t gpio2_pressed) {
    uint8_t buttons = 0u;
    if (gpio2_pressed & (1u << 12))
        buttons |= 1u;
    if (gpio2_pressed & (1u << 13))
        buttons |= 2u;
    return buttons;
}

/* GPIO2 low nibble is physical A,B,X,Y. Nintendo positions differ from the
 * printed Xbox/Stadia labels: physical B->A, A->B, X->Y, Y->X in Switch only. */
static uint8_t profile_face_buttons(uint32_t gpio2_pressed, uint8_t profile) {
    uint8_t result = 0u;
    if (profile == PROFILE_SWITCH) {
        if (gpio2_pressed & 4u)
            result |= 1u;
        if (gpio2_pressed & 8u)
            result |= 2u;
        if (gpio2_pressed & 1u)
            result |= 4u;
        if (gpio2_pressed & 2u)
            result |= 8u;
    } else {
        if (gpio2_pressed & 8u)
            result |= 1u;
        if (gpio2_pressed & 4u)
            result |= 2u;
        if (gpio2_pressed & 2u)
            result |= 4u;
        if (gpio2_pressed & 1u)
            result |= 8u;
    }
    return result;
}

static const char *controller_profile_name(void) {
    if (STADIA_DS_PC && g_controller_profile == PROFILE_DS)
        return "DualSense Wireless Controller";
    if (g_xbox_ble)
        return "Xbox Wireless Controller";
    if (STADIA_BLE_PROFILE && g_controller_profile == PROFILE_STADIA_BLE)
        return "Stadia BLE";
#if STADIA_XBOX_A2DP
    if (g_controller_profile == PROFILE_XBOX)
        return "Stadia Xbox Audio";
    if (STADIA_JACK_AUDIO && g_controller_profile == PROFILE_STADIA)
        return "Stadia Controller Audio";
#endif
    if (g_controller_profile == PROFILE_STADIA)
        return "Stadia Controller";
    return g_controller_profile == PROFILE_XBOX ? PROFILE_BT_NAME : "Pro Controller";
}

static uint8_t profile_next(uint8_t current) {
    return current + 1u < PROFILE_COUNT ? (uint8_t)(current + 1u) : 0u;
}

static uint16_t profile_vendor(uint8_t profile) {
    if (STADIA_DS_PC && profile == PROFILE_DS)
        return 0x054c;
    if (profile == PROFILE_STADIA_BLE && g_xbox_ble)
        return 0x045e;
    if (profile == PROFILE_STADIA || (STADIA_BLE_PROFILE && profile == PROFILE_STADIA_BLE))
        return 0x18d1u;
    return profile == PROFILE_XBOX ? PROFILE_BT_VENDOR : 0x057eu;
}

static uint16_t profile_product(uint8_t profile) {
    if (STADIA_DS_PC && profile == PROFILE_DS)
        return 0x0ce6;
    if (profile == PROFILE_STADIA_BLE && g_xbox_ble)
        return 0x0b13;
    if (profile == PROFILE_STADIA || (STADIA_BLE_PROFILE && profile == PROFILE_STADIA_BLE))
        return 0x9400u;
    return profile == PROFILE_XBOX ? PROFILE_BT_PRODUCT : 0x2009u;
}

static uint8_t profile_input_id(uint8_t profile) {
    return profile == PROFILE_STADIA ? 3u : 1u;
}

static void profile_bt_address(const uint8_t base[6], uint8_t profile, uint8_t out[6]) {
    for (uint32_t i = 0u; i < 6u; ++i)
        out[i] = base[i];
    /* Each mode keeps its own identity; the base is persisted in NVM so the
     * per-mode address is stable across boots. */
    if (profile == PROFILE_XBOX)
        out[2] ^= PROFILE_BT_ADDR_MASK;
    if (STADIA_DS_PC && profile == PROFILE_DS)
        out[2] ^= 0x58;
    if (STADIA_A15 && profile == PROFILE_DS)
        out[2] ^= 1;
#if STADIA_XBOX_A2DP
    if (profile == PROFILE_XBOX)
        out[2] ^= 0x20u;
#endif
    if (profile == PROFILE_STADIA)
        out[2] ^= 0x10u;
    if (STADIA_BLE_PROFILE && profile == PROFILE_STADIA_BLE)
        out[2] ^= 0x08u;
    if (STADIA_BLE_STOCK_REPORT && profile == PROFILE_STADIA_BLE)
        out[2] ^= 0x04u;
    if (STADIA_BLE_SC && profile == PROFILE_STADIA_BLE)
        out[2] ^= 0x02u;
    if (g_xbox_ble && profile == PROFILE_STADIA_BLE)
        out[2] ^= 0x40u;
#if STADIA_JACK_AUDIO
    if (profile == PROFILE_STADIA)
        out[2] ^= 0x20u;
#endif
    /* Host slots 2-4 are separate identities; slot 1 keeps the address
     * existing pairings were made under. */
    host_slot_identity(out, host_slot_for_profile(profile));
}

static uint16_t profile_trigger(uint16_t raw, uint16_t idle) {
    uint32_t delta = idle > raw ? (uint32_t)idle - raw : 0u;
    if (delta <= 40u)
        return 0u;
    if (delta >= XBOX_TRIGGER_SPAN)
        return 1023u;
    return (uint16_t)(((delta - 40u) * 1023u) / (XBOX_TRIGGER_SPAN - 40u));
}

static int16_t profile_axis(uint16_t raw, int invert) {
    int32_t delta = (int32_t)(raw > 4095u ? 4095u : raw) - 2048;
    if (invert)
        delta = -delta;
    if (delta <= -XBOX_STICK_SPAN)
        return (int16_t)-32768;
    if (delta >= XBOX_STICK_SPAN)
        return (int16_t)32767;
    return (int16_t)((delta * (delta < 0 ? 32768 : 32767)) / XBOX_STICK_SPAN);
}

static void profile_put16(uint8_t *p, uint16_t value) {
    p[0] = (uint8_t)value;
    p[1] = (uint8_t)(value >> 8);
}

static uint8_t profile_hat(const pro_input_t *in) {
    switch (in->btn_left & 15u) {
    case 2u:
        return 1u;
    case 6u:
        return 2u;
    case 4u:
        return 3u;
    case 5u:
        return 4u;
    case 1u:
        return 5u;
    case 9u:
        return 6u;
    case 8u:
        return 7u;
    case 10u:
        return 8u;
    default:
        return 0u;
    }
}

/* Xbox BLE's wired PC fallback remains Xbox 360 XUSB. Other active profiles
 * use their own USB HID encoders in usb_wired.h. */
static void profile_xusb_input(const pro_input_t *in, uint8_t out[20]) {
    for (uint32_t i = 0u; i < 20u; ++i)
        out[i] = 0u;
    out[1] = 20u;
    uint16_t buttons = 0u;
    if (in->btn_left & 2u)
        buttons |= 1u;
    if (in->btn_left & 1u)
        buttons |= 2u;
    if (in->btn_left & 8u)
        buttons |= 4u;
    if (in->btn_left & 4u)
        buttons |= 8u;
    if (in->btn_shared & 2u)
        buttons |= 1u << 4; /* Start */
    if (in->btn_shared & 1u)
        buttons |= 1u << 5; /* Back */
    if (in->btn_shared & 8u)
        buttons |= 1u << 6;
    if (in->btn_shared & 4u)
        buttons |= 1u << 7;
    if (in->btn_left & 64u)
        buttons |= 1u << 8;
    if (in->btn_right & 64u)
        buttons |= 1u << 9;
    if (in->btn_shared & 16u)
        buttons |= 1u << 10;
    if (in->btn_right & 8u)
        buttons |= 1u << 12; /* physical A */
    if (in->btn_right & 4u)
        buttons |= 1u << 13;
    if (in->btn_right & 2u)
        buttons |= 1u << 14;
    if (in->btn_right & 1u)
        buttons |= 1u << 15;
    profile_put16(out + 2, buttons);
    uint32_t lt = in->lt > 1023u ? 1023u : in->lt;
    uint32_t rt = in->rt > 1023u ? 1023u : in->rt;
    out[4] = (uint8_t)((lt * 255u + 511u) / 1023u);
    out[5] = (uint8_t)((rt * 255u + 511u) / 1023u);
    profile_put16(out + 6, (uint16_t)profile_axis(in->lx, 0));
    profile_put16(out + 8, (uint16_t)profile_axis(in->ly, 0));
    profile_put16(out + 10, (uint16_t)profile_axis(in->rx, 0));
    profile_put16(out + 12, (uint16_t)profile_axis(in->ry, 0));
}

/* Xbox-style HID input: Report ID 1 + 16 bytes. Classic Bluetooth HIDP,
 * NOT an implementation of BLE HOGP or Xbox console accessory authentication. */
static void profile_xbox_bt_input(const pro_input_t *in, uint8_t out[17]) {
    out[0] = 1u;
    profile_put16(out + 1, (uint16_t)((int32_t)profile_axis(in->lx, 0) + 32768));
    profile_put16(out + 3, (uint16_t)((int32_t)profile_axis(in->ly, 1) + 32768));
    profile_put16(out + 5, (uint16_t)((int32_t)profile_axis(in->rx, 0) + 32768));
    profile_put16(out + 7, (uint16_t)((int32_t)profile_axis(in->ry, 1) + 32768));
    profile_put16(out + 9, in->lt > 1023u ? 1023u : in->lt);
    profile_put16(out + 11, in->rt > 1023u ? 1023u : in->rt);
    out[13] = profile_hat(in);
    uint16_t buttons = 0u;
    if (in->btn_right & 8u)
        buttons |= 1u << 0;
    if (in->btn_right & 4u)
        buttons |= 1u << 1;
    if (in->btn_right & 2u)
        buttons |= 1u << 3;
    if (in->btn_right & 1u)
        buttons |= 1u << 4;
    if (in->btn_left & 64u)
        buttons |= 1u << 6;
    if (in->btn_right & 64u)
        buttons |= 1u << 7;
    if (in->btn_shared & 1u)
        buttons |= 1u << 10;
    if (in->btn_shared & 2u)
        buttons |= 1u << 11;
    if (in->btn_shared & 16u)
        buttons |= 1u << 12;
    if (in->btn_shared & 8u)
        buttons |= 1u << 13;
    if (in->btn_shared & 4u)
        buttons |= 1u << 14;
    profile_put16(out + 14, buttons);
    out[16] = (in->btn_shared & 32u) ? 1u : 0u;
}

static int profile_xusb_rumble(const uint8_t *data, uint32_t len, uint8_t *left, uint8_t *right) {
    if (len != 8u || data[0] != 0u || data[1] != 8u || data[2] != 0u)
        return 0;
    *left = (uint8_t)(((uint32_t)data[3] * 100u + 127u) / 255u);
    *right = (uint8_t)(((uint32_t)data[4] * 100u + 127u) / 255u);
    return 1;
}

/* XUSB non-rumble output packets hosts send during init: guide LED
 * {01,03,mode} and rumble-disable {02,03,00}. Returns 1 for LED, 2 for
 * rumble-disable, 0 otherwise. Accepting them (instead of rejecting) keeps
 * the host log honest: SDL/xpad send the LED packet on every open, and a
 * rejected record looked like a rumble failure. Zero padding to the
 * endpoint size is tolerated; any nonzero tail is not this packet. */
static int profile_xusb_control(const uint8_t *data, uint32_t len) {
    if (len < 3u || data[1] != 3u || (data[0] != 1u && data[0] != 2u))
        return 0;
    if (data[0] == 2u && data[2] != 0u)
        return 0;
    for (uint32_t i = 3u; i < len; ++i)
        if (data[i] != 0u)
            return 0;
    return data[0] == 1u ? 1 : 2;
}

/* Player-LED encodings -> slot 1..4, 0 = LEDs off / unassigned,
 * 0xFF = a pattern that carries no slot (blink/rotate/custom mask);
 * callers keep the previous slot for 0xFF. */
static uint8_t profile_player_from_ds_pad_lights(uint8_t v) {
    /* DualSense ucPadLights: five indicator LEDs, bit5 = change now.
     * SDL writes 0x04/0x0A/0x15/0x1B for players 1..4. */
    switch (v & 0x1Fu) {
    case 0x00u:
        return 0u;
    case 0x04u:
        return 1u;
    case 0x0Au:
        return 2u;
    case 0x15u:
        return 3u;
    case 0x1Bu:
        return 4u;
    default:
        return 0xFFu;
    }
}
static uint8_t profile_player_from_xusb_led(uint8_t mode) {
    /* Xbox 360 guide LED: 0x06..0x09 = player 1..4 steady, 0 = off,
     * the rest are blink/rotate animations with no slot. */
    if (mode >= 0x06u && mode <= 0x09u)
        return (uint8_t)(mode - 0x05u);
    return mode == 0u ? 0u : 0xFFu;
}
static uint8_t profile_player_from_switch_mask(uint8_t mask) {
    /* Switch subcommand 0x30: low nibble = the four player LEDs
     * (high nibble = flashing). SDL/console patterns fill from LED 1:
     * 0x01/0x03/0x07/0x0F for players 1..4. */
    switch (mask & 0x0Fu) {
    case 0x00u:
        return 0u;
    case 0x01u:
        return 1u;
    case 0x03u:
        return 2u;
    case 0x07u:
        return 3u;
    case 0x0Fu:
        return 4u;
    default:
        return 0xFFu;
    }
}
static void profile_player_set(uint8_t player) {
    if (player != 0xFFu)
        g_player_index = player;
}

/* Xbox PID rumble state, one magnitude per actuator in wire order:
 * left trigger, right trigger, strong (left), weak (right). */
static uint8_t profile_xbox_motors[4];
static void profile_bt_rumble_reset(void) {
    for (unsigned i = 0; i < 4; ++i)
        profile_xbox_motors[i] = 0u;
}

static int profile_bt_rumble(const uint8_t *data, uint32_t len, uint8_t *left, uint8_t *right) {
    /* HID report ID 3 + 8-byte PID output. Enable bits select which
     * actuators this packet updates (bit0 weak/right, bit1 strong/left,
     * bit2 right trigger, bit3 left trigger); a cleared bit means "leave
     * that actuator as it was", not zero -- SDL sends trigger-only and
     * main-only updates separately, and zeroing the rest killed the other
     * effect. There are no trigger actuators, so each trigger magnitude
     * folds into the grip motor on its side as a soft-OR: trigger-only
     * effects (ABS, gunfire ticks) keep their authored strength, a
     * trigger layered over grip rumble still adds, and the fold
     * saturates smoothly instead of the old max(), which made the
     * trigger invisible whenever the grip was already stronger. */
    if (len != 9u || data[0] != 3u)
        return 0;
    static const uint8_t enable_bit[4] = {8u, 4u, 2u, 1u};
    for (unsigned i = 0; i < 4; ++i)
        if (data[1] & enable_bit[i])
            profile_xbox_motors[i] = data[2 + i] > 100u ? 100u : data[2 + i];
    *left = rumble_soft_or(profile_xbox_motors[2], profile_xbox_motors[0]);
    *right = rumble_soft_or(profile_xbox_motors[3], profile_xbox_motors[1]);
    return 1;
}

/* Battery percent for host reports. An unknown SOC (gauge has not answered
 * yet, 0xFFFF) must not read as 0%: hosts treat that as a dying battery and
 * SDL reports power state from it. Full matches the Switch battery_byte
 * fallback (0x90) used for the same case. */
static uint8_t profile_battery_percent(uint16_t soc) {
    return soc <= 100u ? (uint8_t)soc : 100u;
}

static uint8_t profile_axis8(uint16_t raw, int invert) {
    uint32_t value = (uint32_t)((int32_t)profile_axis(raw, invert) + 32768);
    return (uint8_t)(1u + (value * 254u + 32767u) / 65535u);
}

static void profile_stadia_input(const pro_input_t *in, uint8_t out[11]) {
    for (uint32_t i = 0u; i < 11u; ++i)
        out[i] = 0u;
    out[0] = 3u;
    uint8_t hat = profile_hat(in);
    out[1] = hat ? (uint8_t)(hat - 1u) : 8u;
    if (in->btn_shared & 32u)
        out[2] |= 1u;
    if (in->btn_shared & 64u)
        out[2] |= 2u;
    /* Bits 2/3 are intentionally zero; don't duplicate analog LT/RT as keys. */
    if (in->btn_shared & 16u)
        out[2] |= 16u;
    if (in->btn_shared & 2u)
        out[2] |= 32u;
    if (in->btn_shared & 1u)
        out[2] |= 64u;
    if (in->btn_shared & 4u)
        out[2] |= 128u;
    if (in->btn_shared & 8u)
        out[3] |= 1u;
    if (in->btn_right & 64u)
        out[3] |= 2u;
    if (in->btn_left & 64u)
        out[3] |= 4u;
    if (in->btn_right & 1u)
        out[3] |= 8u;
    if (in->btn_right & 2u)
        out[3] |= 16u;
    if (in->btn_right & 4u)
        out[3] |= 32u;
    if (in->btn_right & 8u)
        out[3] |= 64u;
    out[4] = profile_axis8(in->lx, 0);
    out[5] = profile_axis8(in->ly, 1);
    out[6] = profile_axis8(in->rx, 0);
    out[7] = profile_axis8(in->ry, 1);
    uint32_t lt = in->lt > 1023u ? 1023u : in->lt, rt = in->rt > 1023u ? 1023u : in->rt;
    out[8] = (uint8_t)((lt * 255u + 511u) / 1023u);
    out[9] = (uint8_t)((rt * 255u + 511u) / 1023u);
}

static int profile_stadia_rumble(const uint8_t *data, uint32_t len, uint8_t *left, uint8_t *right) {
    if (len != 5u || data[0] != 5u)
        return 0;
    uint32_t l = (uint32_t)data[1] | ((uint32_t)data[2] << 8);
    uint32_t r = (uint32_t)data[3] | ((uint32_t)data[4] << 8);
    *left = (uint8_t)((l * 100u + 32767u) / 65535u);
    *right = (uint8_t)((r * 100u + 32767u) / 65535u);
    return 1;
}

/* Full Classic HIDP DATA(input) frame for a non-Switch profile. */
static uint8_t profile_bt_input_frame(const pro_input_t *in, uint8_t out[18]) {
    out[0] = 0xa1u;
#if STADIA_DS_PC
    if (g_controller_profile == PROFILE_DS) {
        uint8_t x[20];
        profile_xusb_input(in, x);
        uint8_t hat = profile_hat(in);
        out[1] = 1;
        out[2] = (profile_axis(in->lx, 0) + 32768) >> 8;
        out[3] = (profile_axis(in->ly, 1) + 32768) >> 8;
        out[4] = (profile_axis(in->rx, 0) + 32768) >> 8;
        out[5] = (profile_axis(in->ry, 1) + 32768) >> 8;
        out[6] = (hat ? hat - 1u : 8u) | ((in->btn_right & 2u) ? 16 : 0) |
                 ((in->btn_right & 8u) ? 32 : 0) | ((in->btn_right & 4u) ? 64 : 0) |
                 ((in->btn_right & 1u) ? 128 : 0);
        out[7] = ((in->btn_left >> 6) & 1) | ((in->btn_right & 64) ? 2 : 0) |
                 ((in->btn_left & 128) ? 4 : 0) | ((in->btn_right & 128) ? 8 : 0) |
                 ((in->btn_shared & 3) << 4) | ((in->btn_shared & 8) ? 64 : 0) |
                 ((in->btn_shared & 4) ? 128 : 0);
        out[8] = ((in->btn_shared & 16) ? 1 : 0) | ((in->btn_shared & 32) ? 2 : 0);
        out[9] = x[4];
        out[10] = x[5];
        return 11;
    }
#endif
    if (g_controller_profile == PROFILE_STADIA) {
        profile_stadia_input(in, out + 1);
        return 12u;
    }
    profile_xbox_bt_input(in, out + 1);
    return 18u;
}

void bt_set_rumble(uint8_t left_pct, uint8_t right_pct);
void bt_set_haptics(uint8_t left_pct, uint8_t right_pct);

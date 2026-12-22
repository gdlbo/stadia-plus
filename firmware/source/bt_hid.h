#pragma once
#include <stdint.h>
#include "controller_profile.h"
#include "host_log.h"
#include "xbox_hid_descriptor.h"
#include "stadia_hid_descriptor.h"
#include "switch_rumble.h"
#include "switch_pro.h"
#if STADIA_BLE_PROFILE
#include "ble_hogp.h"
#endif
#if STADIA_XBOX_A2DP
#include "a2dp_sink.h"
#define BT_CHANNELS 5u
#define BT_ACL_REASM_BYTES 2048u
#else
#define BT_CHANNELS 3u
#define BT_ACL_REASM_BYTES 700u
#endif

/* Callbacks provided by main.c */
void bt_uart_write(const uint8_t *data, uint32_t len);
void bt_log_acl_tx(uint16_t cid, const uint8_t *payload, uint16_t plen);
void bt_set_rumble(uint8_t left_pct, uint8_t right_pct);
void bt_acl_completed(void);

typedef struct {
    uint16_t acl_handle;
    uint8_t bd_addr[6];
    uint8_t peer_bd_addr[6];
    uint8_t connected;
#if STADIA_XBOX_A2DP
    uint8_t encrypted;
#endif
    uint8_t hid_ready;
    uint8_t report_mode; /* 0x3F default, 0x30 full */
    uint8_t timer;
    uint8_t player_leds;
    uint8_t acl_in_flight;
    uint8_t battery_byte; /* Switch Pro pkt[3]: upper nibble level+chg, low nibble 0 */
    uint8_t rumble_enabled;

    /* Outgoing HID reconnect state:
     * 0=idle, 1=paging, 2=auth, 3=encrypt, 4=open_hid_ctrl, 5=open_hid_intr */
    uint8_t reconn_state;

    /* L2CAP channel tracking: 0=SDP(0x0001), 1=HID_CTRL(0x0011), 2=HID_INTR(0x0013) */
    uint16_t l2cap_host_cid[BT_CHANNELS];
    uint8_t l2cap_open[BT_CHANNELS];
    uint8_t l2cap_cfg_rx[BT_CHANNELS];
    uint8_t l2cap_cfg_tx[BT_CHANNELS];
    uint8_t l2cap_sig_id;

    /* HCI ACL L2CAP reassembly state */
    uint16_t reasm_expect;
    uint16_t reasm_len;
    uint16_t reasm_cid;
} bt_hid_state_t;

static bt_hid_state_t g_bt;
static uint8_t g_acl_reasm[BT_ACL_REASM_BYTES] AUDIO_RAM;
#if STADIA_XBOX_A2DP
typedef struct {
    uint16_t cid, len;
    uint8_t payload[400];
} bt_pending_acl_t;
static bt_pending_acl_t g_acl_pending[8] AUDIO_RAM;
static uint8_t g_acl_pending_read, g_acl_pending_write, g_acl_limit = 8u;
static uint32_t g_audio_rx_acl, g_audio_rx_l2, g_audio_rx_media, g_audio_rx_unrouted;
static uint32_t g_audio_rx_rejected;
static uint16_t g_audio_rx_last_cid, g_audio_rx_last_length;
static void bt_acl_flush(void);
#endif

#if STADIA_A15
#include "ds_feedback.h"
#endif
static void bt_hid_init_state(const uint8_t bd_addr[6]) {
    profile_bt_rumble_reset();
#if STADIA_A15
    ds_fb.extended = ds_fb.light = ds_fb.seq = ds_fb.player = 0;
    g_player_index = 0;
#endif
#if STADIA_XBOX_A2DP
    a2dp_reset();
    g_acl_pending_read = g_acl_pending_write = 0u;
    g_audio_rx_acl = g_audio_rx_l2 = g_audio_rx_media = g_audio_rx_unrouted = 0u;
    g_audio_rx_rejected = 0u;
    g_audio_rx_last_cid = g_audio_rx_last_length = 0u;
#endif
    uint8_t keep_bat = g_bt.battery_byte ? g_bt.battery_byte : 0x90u;
    g_bt.acl_handle = 0u;
    for (uint32_t i = 0u; i < 6u; ++i) {
        g_bt.bd_addr[i] = bd_addr[i];
        g_bt.peer_bd_addr[i] = 0u;
    }
    g_bt.connected = 0u;
#if STADIA_BLE_PROFILE
    if (g_controller_profile == PROFILE_STADIA_BLE)
        ble_link_reset(bd_addr);
#endif
#if STADIA_XBOX_A2DP
    g_bt.encrypted = 0u;
#endif
    g_bt.hid_ready = 0u;
    g_bt.report_mode = 0x3Fu;
    g_bt.timer = 0u;
    g_bt.player_leds = 0u;
    g_bt.acl_in_flight = 0u;
    g_bt.battery_byte = keep_bat;
    g_bt.rumble_enabled = 1u;
    g_bt.reconn_state = 0u;
    for (uint32_t i = 0u; i < BT_CHANNELS; ++i) {
        g_bt.l2cap_host_cid[i] = 0u;
        g_bt.l2cap_open[i] = 0u;
        g_bt.l2cap_cfg_rx[i] = 0u;
        g_bt.l2cap_cfg_tx[i] = 0u;
    }
    g_bt.l2cap_sig_id = 1u;
    g_bt.reasm_expect = 0u;
    g_bt.reasm_len = 0u;
    g_bt.reasm_cid = 0u;
}

static void bt_handle_num_completed_packets(const uint8_t *buf, uint32_t len) {
    if (len < 3u) {
        return;
    }
    uint8_t n = buf[2];
    for (uint8_t i = 0u; i < n && (3u + (uint32_t)i * 4u + 3u) < len; ++i) {
        uint16_t h = (uint16_t)buf[3u + i * 4u] | ((uint16_t)buf[4u + i * 4u] << 8);
        if (h != g_bt.acl_handle) {
            continue;
        }
        uint16_t done = (uint16_t)buf[5u + i * 4u] | ((uint16_t)buf[6u + i * 4u] << 8);
        if (done)
            bt_acl_completed();
        if (done >= g_bt.acl_in_flight) {
            g_bt.acl_in_flight = 0u;
        } else {
            g_bt.acl_in_flight = (uint8_t)(g_bt.acl_in_flight - (uint8_t)done);
        }
    }
#if STADIA_XBOX_A2DP
    bt_acl_flush();
#endif
}

#if STADIA_XBOX_A2DP
static void hci_send_acl_now(uint16_t cid, const uint8_t *payload, uint16_t plen) {
#else
static void hci_send_acl(uint16_t cid, const uint8_t *payload, uint16_t plen) {
#endif
    if (!g_bt.connected) {
        return;
    }
    if (g_bt.acl_in_flight < 255u) {
        g_bt.acl_in_flight++;
    }
    uint8_t hdr[9];
#if STADIA_BLE_SC
    if (g_controller_profile == PROFILE_STADIA_BLE && cid >= 0xfffeu) {
        hdr[0] = 2;
        hdr[1] = (uint8_t)g_bt.acl_handle;
        hdr[2] = (uint8_t)((g_bt.acl_handle >> 8) | (cid == 0xffffu ? 0x10u : 0u));
        hdr[3] = (uint8_t)plen;
        hdr[4] = (uint8_t)(plen >> 8);
        bt_uart_write(hdr, 5);
        bt_uart_write(payload, plen);
        return;
    }
#endif
    uint16_t acl_len = (uint16_t)(plen + 4u);
    hdr[0] = 0x02u; /* HCI ACL Data */
    hdr[1] = (uint8_t)(g_bt.acl_handle & 0xFFu);
    hdr[2] =
        (uint8_t)(((g_bt.acl_handle >> 8) & 0x0Fu) |
                  ((STADIA_BLE_PROFILE && g_controller_profile == PROFILE_STADIA_BLE) ? 0u
                                                                                      : 0x20u));
    hdr[3] = (uint8_t)(acl_len & 0xFFu);
    hdr[4] = (uint8_t)(acl_len >> 8);
    hdr[5] = (uint8_t)(plen & 0xFFu);
    hdr[6] = (uint8_t)(plen >> 8);
    hdr[7] = (uint8_t)(cid & 0xFFu);
    hdr[8] = (uint8_t)(cid >> 8);
    bt_uart_write(hdr, 9u);
    if (plen > 0u) {
        bt_uart_write(payload, plen);
    }
    bt_log_acl_tx(cid, payload, plen);
}

#if STADIA_XBOX_A2DP
static void bt_acl_flush(void) {
    while (g_bt.connected && g_acl_pending_read != g_acl_pending_write &&
           g_bt.acl_in_flight < g_acl_limit) {
        bt_pending_acl_t *p = &g_acl_pending[g_acl_pending_read & 7u];
        hci_send_acl_now(p->cid, p->payload, p->len);
        ++g_acl_pending_read;
    }
}
#endif

#if STADIA_XBOX_A2DP
static void hci_send_acl(uint16_t cid, const uint8_t *payload, uint16_t plen) {
    if (!g_bt.connected)
        return;
    if (g_bt.acl_in_flight >= g_acl_limit || g_acl_pending_read != g_acl_pending_write) {
        if (plen > 400u || (uint8_t)(g_acl_pending_write - g_acl_pending_read) >= 8u) {
            g_a2dp.stop_requested = 1u;
            return; /* bounded failure, never overwrite a queued response */
        }
        bt_pending_acl_t *p = &g_acl_pending[g_acl_pending_write & 7u];
        p->cid = cid;
        p->len = plen;
        for (unsigned i = 0; i < plen; ++i)
            p->payload[i] = payload[i];
        ++g_acl_pending_write;
        bt_acl_flush();
        return;
    }
    hci_send_acl_now(cid, payload, plen);
}
#endif

static void l2cap_send_sig(uint8_t code, uint8_t id, const uint8_t *data, uint16_t dlen) {
    uint8_t buf[32];
    if ((uint32_t)dlen + 4u > sizeof(buf)) {
        return;
    }
    buf[0] = code;
    buf[1] = id;
    buf[2] = (uint8_t)(dlen & 0xFFu);
    buf[3] = (uint8_t)(dlen >> 8);
    for (uint16_t i = 0u; i < dlen; ++i) {
        buf[4u + i] = data[i];
    }
    hci_send_acl(0x0001u, buf, (uint16_t)(dlen + 4u));
}

#if STADIA_BLE_SC
static void ble_send_hci_fragments(uint16_t cid, const uint8_t *p, uint16_t n) {
    if (n > 256u || g_ble_hci_bytes < 27u)
        return;
    uint8_t packet[260];
    ble_put16(packet, n);
    ble_put16(packet + 2, cid);
    ble_copy(packet + 4, p, n);
    uint16_t at = 0, total = n + 4u;
    while (at < total) {
        uint16_t bytes = total - at;
        if (bytes > g_ble_hci_bytes)
            bytes = g_ble_hci_bytes;
        hci_send_acl(at ? 0xffffu : 0xfffeu, packet + at, bytes);
        at += bytes;
    }
}
#endif

static uint8_t l2cap_next_sig_id(void) {
    uint8_t id = g_bt.l2cap_sig_id++;
    if (g_bt.l2cap_sig_id == 0u) {
        g_bt.l2cap_sig_id = 1u;
    }
    return id ? id : 1u;
}

static void l2cap_send_conn_req(uint16_t psm, uint16_t scid) {
    uint8_t req[4] = {(uint8_t)(psm & 0xFFu), (uint8_t)(psm >> 8), (uint8_t)(scid & 0xFFu),
                      (uint8_t)(scid >> 8)};
    l2cap_send_sig(0x02u, l2cap_next_sig_id(), req, 4u);
}

static void l2cap_send_config_req(uint16_t dcid) {
    uint8_t cfg[8];
    cfg[0] = (uint8_t)(dcid & 0xFFu);
    cfg[1] = (uint8_t)(dcid >> 8);
    cfg[2] = 0x00u;
    cfg[3] = 0x00u;
    /* Option: MTU (type=0x01, len=0x02, val=672 = 0x02A0) */
    cfg[4] = 0x01u;
    cfg[5] = 0x02u;
    cfg[6] = 0xA0u;
    cfg[7] = 0x02u;
    l2cap_send_sig(0x04u, l2cap_next_sig_id(), cfg, 8u);
}

/* Standard Switch Pro Controller HID Report Descriptor (170 bytes) */
static const uint8_t k_switch_hid_desc[] = {
    0x05u, 0x01u, 0x09u, 0x05u, 0xA1u, 0x01u, 0x06u, 0x01u, 0xFFu, 0x85u, 0x21u, 0x09u, 0x21u,
    0x75u, 0x08u, 0x95u, 0x30u, 0x81u, 0x02u, 0x85u, 0x30u, 0x09u, 0x30u, 0x75u, 0x08u, 0x95u,
    0x30u, 0x81u, 0x02u, 0x85u, 0x31u, 0x09u, 0x31u, 0x75u, 0x08u, 0x96u, 0x69u, 0x01u, 0x81u,
    0x02u, 0x85u, 0x32u, 0x09u, 0x32u, 0x75u, 0x08u, 0x96u, 0x69u, 0x01u, 0x81u, 0x02u, 0x85u,
    0x33u, 0x09u, 0x33u, 0x75u, 0x08u, 0x96u, 0x69u, 0x01u, 0x81u, 0x02u, 0x85u, 0x3Fu, 0x05u,
    0x09u, 0x19u, 0x01u, 0x29u, 0x10u, 0x15u, 0x00u, 0x25u, 0x01u, 0x75u, 0x01u, 0x95u, 0x10u,
    0x81u, 0x02u, 0x05u, 0x01u, 0x09u, 0x39u, 0x15u, 0x00u, 0x25u, 0x07u, 0x75u, 0x04u, 0x95u,
    0x01u, 0x81u, 0x42u, 0x05u, 0x09u, 0x75u, 0x04u, 0x95u, 0x01u, 0x81u, 0x01u, 0x05u, 0x01u,
    0x09u, 0x30u, 0x09u, 0x31u, 0x09u, 0x33u, 0x09u, 0x34u, 0x16u, 0x00u, 0x00u, 0x27u, 0xFFu,
    0xFFu, 0x00u, 0x00u, 0x75u, 0x10u, 0x95u, 0x04u, 0x81u, 0x02u, 0x06u, 0x00u, 0xFFu, 0x85u,
    0x01u, 0x09u, 0x01u, 0x75u, 0x08u, 0x95u, 0x30u, 0x91u, 0x02u, 0x85u, 0x10u, 0x09u, 0x10u,
    0x75u, 0x08u, 0x95u, 0x30u, 0x91u, 0x02u, 0x85u, 0x11u, 0x09u, 0x11u, 0x75u, 0x08u, 0x95u,
    0x30u, 0x91u, 0x02u, 0x85u, 0x12u, 0x09u, 0x12u, 0x75u, 0x08u, 0x95u, 0x30u, 0x91u, 0x02u,
    0xC0u};

/* Build SDP HID record (handle 0x00010000) into dst, returns byte length */
static uint16_t sdp_build_hid_record(uint8_t *dst) {
    uint16_t p = 0u;
    /* Reserve 2 bytes for outer DataElementSequence (0x35, len) -> actually 0x36 (16-bit len) */
    dst[p++] = 0x36u;
    uint16_t seq_len_pos = p;
    p += 2u;

    /* 0x0000: ServiceRecordHandle = 0x00010000 */
    dst[p++] = 0x09u;
    dst[p++] = 0x00u;
    dst[p++] = 0x00u;
    dst[p++] = 0x0Au;
    dst[p++] = 0x00u;
    dst[p++] = 0x01u;
    dst[p++] = 0x00u;
    dst[p++] = 0x00u;

    /* 0x0001: ServiceClassIDList = { UUID16(0x1124) } */
    dst[p++] = 0x09u;
    dst[p++] = 0x00u;
    dst[p++] = 0x01u;
    dst[p++] = 0x35u;
    dst[p++] = 0x03u;
    dst[p++] = 0x19u;
    dst[p++] = 0x11u;
    dst[p++] = 0x24u;

    /* 0x0004: ProtocolDescriptorList = { {L2CAP, 0x0011}, {HIDP} } */
    dst[p++] = 0x09u;
    dst[p++] = 0x00u;
    dst[p++] = 0x04u;
    dst[p++] = 0x35u;
    dst[p++] = 0x0Du;
    dst[p++] = 0x35u;
    dst[p++] = 0x06u;
    dst[p++] = 0x19u;
    dst[p++] = 0x01u;
    dst[p++] = 0x00u;
    dst[p++] = 0x09u;
    dst[p++] = 0x00u;
    dst[p++] = 0x11u;
    dst[p++] = 0x35u;
    dst[p++] = 0x03u;
    dst[p++] = 0x19u;
    dst[p++] = 0x00u;
    dst[p++] = 0x11u;

    /* 0x000D: AdditionalProtocolDescriptorLists = { { {L2CAP, 0x0013}, {HIDP} } } */
    dst[p++] = 0x09u;
    dst[p++] = 0x00u;
    dst[p++] = 0x0Du;
    dst[p++] = 0x35u;
    dst[p++] = 0x0Fu;
    dst[p++] = 0x35u;
    dst[p++] = 0x0Du;
    dst[p++] = 0x35u;
    dst[p++] = 0x06u;
    dst[p++] = 0x19u;
    dst[p++] = 0x01u;
    dst[p++] = 0x00u;
    dst[p++] = 0x09u;
    dst[p++] = 0x00u;
    dst[p++] = 0x13u;
    dst[p++] = 0x35u;
    dst[p++] = 0x03u;
    dst[p++] = 0x19u;
    dst[p++] = 0x00u;
    dst[p++] = 0x11u;

    /* 0x0100: ServiceName (keep the original Switch/legacy identity). */
    dst[p++] = 0x09u;
    dst[p++] = 0x01u;
    dst[p++] = 0x00u;
    const char *sname = (STADIA_PC_GENERIC && g_controller_profile == PROFILE_XBOX) ||
                                g_controller_profile == PROFILE_STADIA
                            ? controller_profile_name()
                            : "Wireless Gamepad";
    uint8_t service_len = 0u;
    while (sname[service_len])
        ++service_len;
    dst[p++] = 0x25u;
    dst[p++] = service_len;
    for (uint32_t i = 0u; i < service_len; ++i) {
        dst[p++] = (uint8_t)sname[i];
    }

    /* 0x0200: HIDDeviceReleaseNumber. Emulated profiles report BCD 99.99
     * (PROFILE_REPORTED_FW_BCD: never read as outdated firmware); the
     * native Stadia profile reports the stock 1.00
     * (STADIA_REPORTED_FW_BCD). */
    {
        uint16_t rel = (g_controller_profile == PROFILE_STADIA ||
                        g_controller_profile == PROFILE_STADIA_BLE)
                           ? STADIA_REPORTED_FW_BCD
                           : PROFILE_REPORTED_FW_BCD;
        dst[p++] = 0x09u;
        dst[p++] = 0x02u;
        dst[p++] = 0x00u;
        dst[p++] = 0x09u;
        dst[p++] = (uint8_t)(rel >> 8);
        dst[p++] = (uint8_t)rel;
    }

    /* 0x0201: HIDParserVersion = 0x0111 */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x01u;
    dst[p++] = 0x09u;
    dst[p++] = 0x01u;
    dst[p++] = 0x11u;

    /* 0x0202: HIDDeviceSubclass = 0x08 (Gamepad) */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x02u;
    dst[p++] = 0x08u;
    dst[p++] = 0x08u;

    /* 0x0203: HIDCountryCode = 0x21 */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x03u;
    dst[p++] = 0x08u;
    dst[p++] = 0x21u;

    /* 0x0204: HIDVirtualCable = true */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x04u;
    dst[p++] = 0x28u;
    dst[p++] = 0x01u;

    /* 0x0205: HIDReconnectInitiate = true */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x05u;
    dst[p++] = 0x28u;
    dst[p++] = 0x01u;

    /* 0x0206: HIDDescriptorList = { { 0x22 (Report), str(k_switch_hid_desc) } } */
    const uint8_t *descriptor =
        g_controller_profile == PROFILE_STADIA
            ? k_stadia_hid_desc
            : (g_controller_profile == PROFILE_XBOX ? k_xbox_hid_desc : k_switch_hid_desc);
    uint16_t dlen = g_controller_profile == PROFILE_STADIA
                        ? sizeof(k_stadia_hid_desc)
                        : (g_controller_profile == PROFILE_XBOX ? sizeof(k_xbox_hid_desc)
                                                                : sizeof(k_switch_hid_desc));
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x06u;
#if STADIA_DS_PC
    /* DS5 Bluetooth simple-mode ID 1: four axes, hat, 14 buttons,
     * six reserved bits and two triggers. No enhanced-mode advertisement. */
    static const uint8_t ds_simple[] = {
        5,    1,    9,    5,    0xa1, 1,    0x85, 1,    9,    0x30, 9,    0x31, 9,    0x32, 9,
        0x35, 0x15, 0,    0x26, 255,  0,    0x75, 8,    0x95, 4,    0x81, 2,    9,    0x39, 0x25,
        7,    0x75, 4,    0x95, 1,    0x81, 0x42, 5,    9,    0x19, 1,    0x29, 14,   0x25, 1,
        0x75, 1,    0x95, 14,   0x81, 2,    0x75, 6,    0x95, 1,    0x81, 3,    5,    1,    9,
        0x33, 9,    0x34, 0x26, 255,  0,    0x75, 8,    0x95, 2,    0x81, 2,
#if STADIA_A15
        6,    0,    0xff, 0x85, 0x31, 9,    0x31, 0x95, 77,   0x81, 2,    9,    0x31, 0x91, 2,
        0x85, 5,    9,    5,    0x95, 40,   0xb1, 2,    0x85, 9,    9,    9,    0x95, 19,   0xb1,
        2,    0x85, 0x20, 9,    0x20, 0x95, 63,   0xb1, 2,
#endif
        0xc0};
    if (g_controller_profile == PROFILE_DS) {
        descriptor = ds_simple;
        dlen = sizeof(ds_simple);
    }
#endif
    if (g_controller_profile == PROFILE_XBOX) {
        /* Xbox's 283-byte map does not fit 8-bit SDP element lengths. */
        dst[p++] = 0x36u;
        dst[p++] = (uint8_t)((dlen + 8u) >> 8);
        dst[p++] = (uint8_t)(dlen + 8u);
        dst[p++] = 0x36u;
        dst[p++] = (uint8_t)((dlen + 5u) >> 8);
        dst[p++] = (uint8_t)(dlen + 5u);
        dst[p++] = 0x08u;
        dst[p++] = 0x22u;
        dst[p++] = 0x26u;
        dst[p++] = (uint8_t)(dlen >> 8);
        dst[p++] = (uint8_t)dlen;
    } else {
        dst[p++] = 0x35u;
        dst[p++] = (uint8_t)(dlen + 6u);
        dst[p++] = 0x35u;
        dst[p++] = (uint8_t)(dlen + 4u);
        dst[p++] = 0x08u;
        dst[p++] = 0x22u;
        dst[p++] = 0x25u;
        dst[p++] = (uint8_t)dlen;
    }
    for (uint16_t i = 0u; i < dlen; ++i) {
        dst[p++] = descriptor[i];
    }

    /* 0x0207: HIDLANGIDBaseList = { { 0x0409 (en-US), 0x0100 } }.
     * Mandatory in the HID profile; hosts validating the record against
     * the profile table rejected records without it. */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x07u;
    dst[p++] = 0x35u;
    dst[p++] = 0x08u;
    dst[p++] = 0x35u;
    dst[p++] = 0x06u;
    dst[p++] = 0x09u;
    dst[p++] = 0x04u;
    dst[p++] = 0x09u;
    dst[p++] = 0x09u;
    dst[p++] = 0x01u;
    dst[p++] = 0x00u;

    /* 0x0208: HIDSDPDisable = false (SDP and HID channels coexist) */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x08u;
    dst[p++] = 0x28u;
    dst[p++] = 0x00u;

    /* 0x0209: HIDBatteryPower = true */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x09u;
    dst[p++] = 0x28u;
    dst[p++] = 0x01u;

    /* 0x020A: HIDRemoteWake = false */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x0Au;
    dst[p++] = 0x28u;
    dst[p++] = 0x00u;

    /* 0x020B: HIDProfileVersion = 0x0100 */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x0Bu;
    dst[p++] = 0x09u;
    dst[p++] = 0x01u;
    dst[p++] = 0x00u;

    /* 0x020C: HIDSupervisionTimeout = 0x0C80 slots (2 s) */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x0Cu;
    dst[p++] = 0x09u;
    dst[p++] = 0x0Cu;
    dst[p++] = 0x80u;

    /* 0x020D: HIDNormallyConnectable = true. This was emitted as 0x020E,
     * which is HIDBootDevice: hosts read a boot-device claim we do not
     * implement and never saw the normally-connectable flag. */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x0Du;
    dst[p++] = 0x28u;
    dst[p++] = 0x01u;

    /* 0x020E: HIDBootDevice = false (report protocol only) */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x0Eu;
    dst[p++] = 0x28u;
    dst[p++] = 0x00u;

    uint16_t inner = (uint16_t)(p - 3u);
    dst[seq_len_pos] = (uint8_t)(inner >> 8);
    dst[seq_len_pos + 1u] = (uint8_t)(inner & 0xFFu);
    return p;
}

/* Build SDP PnP Information record (handle 0x00010001, VID=0x057E, PID=0x2009) */
static uint16_t sdp_build_pnp_record(uint8_t *dst) {
    uint16_t p = 0u;
    uint16_t vendor = profile_vendor(g_controller_profile);
    uint16_t product = profile_product(g_controller_profile);
    dst[p++] = 0x35u;
    uint16_t len_pos = p++;

    /* 0x0000: ServiceRecordHandle = 0x00010001 */
    dst[p++] = 0x09u;
    dst[p++] = 0x00u;
    dst[p++] = 0x00u;
    dst[p++] = 0x0Au;
    dst[p++] = 0x00u;
    dst[p++] = 0x01u;
    dst[p++] = 0x00u;
    dst[p++] = 0x01u;

    /* 0x0001: ServiceClassIDList = { UUID16(0x1200) } */
    dst[p++] = 0x09u;
    dst[p++] = 0x00u;
    dst[p++] = 0x01u;
    dst[p++] = 0x35u;
    dst[p++] = 0x03u;
    dst[p++] = 0x19u;
    dst[p++] = 0x12u;
    dst[p++] = 0x00u;

    /* 0x0200: SpecificationID = 0x0103 */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x00u;
    dst[p++] = 0x09u;
    dst[p++] = 0x01u;
    dst[p++] = 0x03u;

    /* 0x0201: VendorID = 0x057E (Nintendo) */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x01u;
    dst[p++] = 0x09u;
    dst[p++] = (uint8_t)(vendor >> 8);
    dst[p++] = (uint8_t)vendor;

    /* 0x0202: ProductID = 0x2009 (Pro Controller) */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x02u;
    dst[p++] = 0x09u;
    dst[p++] = (uint8_t)(product >> 8);
    dst[p++] = (uint8_t)product;

    /* 0x0203: Version, same split as HIDDeviceReleaseNumber above. */
    {
        uint16_t rel = (g_controller_profile == PROFILE_STADIA ||
                        g_controller_profile == PROFILE_STADIA_BLE)
                           ? STADIA_REPORTED_FW_BCD
                           : PROFILE_REPORTED_FW_BCD;
        dst[p++] = 0x09u;
        dst[p++] = 0x02u;
        dst[p++] = 0x03u;
        dst[p++] = 0x09u;
        dst[p++] = (uint8_t)(rel >> 8);
        dst[p++] = (uint8_t)rel;
    }

    /* 0x0204: PrimaryRecord = true */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x04u;
    dst[p++] = 0x28u;
    dst[p++] = 0x01u;

    /* 0x0205: VendorIDSource = 0x0002 (USB-IF) */
    dst[p++] = 0x09u;
    dst[p++] = 0x02u;
    dst[p++] = 0x05u;
    dst[p++] = 0x09u;
    dst[p++] = 0x00u;
    dst[p++] = 0x02u;

    dst[len_pos] = (uint8_t)(p - 2u);
    return p;
}

static int buf_contains_u16_be(const uint8_t *b, uint16_t len, uint16_t val) {
    uint8_t hi = (uint8_t)(val >> 8);
    uint8_t lo = (uint8_t)(val & 0xFFu);
    for (uint16_t i = 0u; i + 1u < len; ++i) {
        if (b[i] == hi && b[i + 1u] == lo) {
            return 1;
        }
    }
    return 0;
}

static uint16_t sdp_de_size(const uint8_t *p, uint16_t avail) {
    if (avail == 0u) {
        return 0u;
    }
    uint8_t size_desc = p[0] & 0x07u;
    if ((p[0] & 0xF8u) == 0u) {
        return 1u; /* Nil */
    }
    if (size_desc <= 4u) {
        return (uint16_t)(1u + (1u << size_desc));
    }
    if (size_desc == 5u && avail >= 2u) {
        return (uint16_t)(2u + p[1]);
    }
    if (size_desc == 6u && avail >= 3u) {
        return (uint16_t)(3u + (((uint16_t)p[1] << 8) | p[2]));
    }
    return 0u;
}

static uint16_t sdp_parse_cont_offset(const uint8_t *cont, uint16_t avail) {
    if (avail >= 3u && cont[0] == 0x02u) {
        return (uint16_t)(((uint16_t)cont[1] << 8) | cont[2]);
    }
    return 0u;
}

static void sdp_send_attr_chunk(uint16_t hcid, uint8_t rsp_pdu_id, uint8_t tid_hi, uint8_t tid_lo,
                                const uint8_t *full_list, uint16_t full_len, uint16_t max_bytes,
                                uint16_t offset) {
    static uint8_t rsp[400];
    if (max_bytes == 0u) {
        max_bytes = 64u;
    }
    if (max_bytes > 380u) {
        max_bytes = 380u;
    }
    if (offset > full_len) {
        offset = full_len;
    }
    uint16_t chunk = (uint16_t)(full_len - offset);
    if (chunk > max_bytes) {
        chunk = max_bytes;
    }
    for (uint16_t i = 0u; i < chunk; ++i) {
        rsp[7u + i] = full_list[offset + i];
    }
    uint16_t cont_sz = 1u;
    if ((uint32_t)offset + (uint32_t)chunk < (uint32_t)full_len) {
        uint16_t next_off = (uint16_t)(offset + chunk);
        rsp[7u + chunk] = 0x02u;
        rsp[8u + chunk] = (uint8_t)(next_off >> 8);
        rsp[9u + chunk] = (uint8_t)(next_off & 0xFFu);
        cont_sz = 3u;
    } else {
        rsp[7u + chunk] = 0x00u;
    }
    uint16_t param_len = (uint16_t)(2u + chunk + cont_sz);
    rsp[0] = rsp_pdu_id;
    rsp[1] = tid_hi;
    rsp[2] = tid_lo;
    rsp[3] = (uint8_t)(param_len >> 8);
    rsp[4] = (uint8_t)(param_len & 0xFFu);
    rsp[5] = (uint8_t)(chunk >> 8);
    rsp[6] = (uint8_t)(chunk & 0xFFu);
    hci_send_acl(hcid, rsp, (uint16_t)(7u + chunk + cont_sz));
}

static void sdp_handle_pdu(const uint8_t *pdu, uint16_t plen) {
    if (plen < 5u || !g_bt.l2cap_open[0]) {
        return;
    }
    uint8_t pdu_id = pdu[0];
    uint8_t tid_hi = pdu[1];
    uint8_t tid_lo = pdu[2];
    uint16_t hcid = g_bt.l2cap_host_cid[0];

    uint8_t rsp[STADIA_XBOX_A2DP ? 32u : 24u];
    /* HID (457 B worst case, Xbox descriptor) + PnP + A2DP + outer header
     * needs 583 B; the old 512 B non-A2DP size overflowed by one byte
     * when HID+PnP were requested together. */
    static uint8_t full_list[640u];
    uint16_t rlen = 0u;

    if (pdu_id == 0x02u) {
        /* SDP_ServiceSearchRequest */
        uint16_t cnt = 0u;
        uint32_t handles[STADIA_XBOX_A2DP ? 3u : 2u] = {0u};
        if (buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x1124u) ||
            buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x0100u)) {
            handles[cnt++] = 0x00010000u;
        }
        if (buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x1200u) ||
            buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x0100u)) {
            handles[cnt++] = 0x00010001u;
        }
#if STADIA_XBOX_A2DP
        if (profile_has_audio(g_controller_profile) &&
            (buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x110bu) ||
             buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x110du) ||
             buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x0100u) ||
             buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x1002u)))
            handles[cnt++] = 0x10002u;
#endif
        uint16_t param_len = (uint16_t)(5u + cnt * 4u);
        rsp[rlen++] = 0x03u;
        rsp[rlen++] = tid_hi;
        rsp[rlen++] = tid_lo;
        rsp[rlen++] = (uint8_t)(param_len >> 8);
        rsp[rlen++] = (uint8_t)(param_len & 0xFFu);
        rsp[rlen++] = (uint8_t)(cnt >> 8);
        rsp[rlen++] = (uint8_t)(cnt & 0xFFu);
        rsp[rlen++] = (uint8_t)(cnt >> 8);
        rsp[rlen++] = (uint8_t)(cnt & 0xFFu);
        for (uint16_t i = 0u; i < cnt; ++i) {
            rsp[rlen++] = (uint8_t)(handles[i] >> 24);
            rsp[rlen++] = (uint8_t)(handles[i] >> 16);
            rsp[rlen++] = (uint8_t)(handles[i] >> 8);
            rsp[rlen++] = (uint8_t)(handles[i] & 0xFFu);
        }
        rsp[rlen++] = 0x00u; /* ContinuationState = 0 */
        hci_send_acl(hcid, rsp, rlen);
    } else if (pdu_id == 0x04u && plen >= 13u) {
        /* SDP_ServiceAttributeRequest */
        uint32_t handle = ((uint32_t)pdu[5] << 24) | ((uint32_t)pdu[6] << 16) |
                          ((uint32_t)pdu[7] << 8) | (uint32_t)pdu[8];
        uint16_t max_bytes = (uint16_t)(((uint16_t)pdu[9] << 8) | pdu[10]);
        uint16_t idlist_len = sdp_de_size(&pdu[11], (uint16_t)(plen - 11u));
        uint16_t cont_pos = (uint16_t)(11u + idlist_len);
        uint16_t offset = (idlist_len > 0u && cont_pos < plen)
                              ? sdp_parse_cont_offset(&pdu[cont_pos], (uint16_t)(plen - cont_pos))
                              : 0u;
        if (handle != 0x00010000u && handle != 0x00010001u
#if STADIA_XBOX_A2DP
            && !(profile_has_audio(g_controller_profile) && handle == 0x10002u)
#endif
        ) {
            /* SDP_ErrorResponse: Invalid Service Record Handle (0x0002) */
            rsp[0] = 0x01u;
            rsp[1] = tid_hi;
            rsp[2] = tid_lo;
            rsp[3] = 0x00u;
            rsp[4] = 0x02u;
            rsp[5] = 0x00u;
            rsp[6] = 0x02u;
            hci_send_acl(hcid, rsp, 7u);
            return;
        }
        uint16_t full_len =
#if STADIA_XBOX_A2DP
            handle == 0x10002u ? a2dp_sdp_record(full_list) :
#endif
            (handle == 0x00010001u) ? sdp_build_pnp_record(full_list)
                                    : sdp_build_hid_record(full_list);
        sdp_send_attr_chunk(hcid, 0x05u, tid_hi, tid_lo, full_list, full_len, max_bytes, offset);
    } else if (pdu_id == 0x06u && plen >= 10u) {
        /* SDP_ServiceSearchAttributeRequest */
        uint16_t pat_len = sdp_de_size(&pdu[5], (uint16_t)(plen - 5u));
        uint16_t max_bytes = 256u;
        uint16_t offset = 0u;
        if (pat_len > 0u && (uint32_t)5u + pat_len + 3u <= plen) {
            uint16_t pos = (uint16_t)(5u + pat_len);
            max_bytes = (uint16_t)(((uint16_t)pdu[pos] << 8) | pdu[pos + 1u]);
            pos += 2u;
            uint16_t idlist_len = sdp_de_size(&pdu[pos], (uint16_t)(plen - pos));
            if (idlist_len > 0u && pos + idlist_len < plen) {
                offset = sdp_parse_cont_offset(&pdu[pos + idlist_len],
                                               (uint16_t)(plen - (pos + idlist_len)));
            }
        }
        int want_pnp = buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x1200u);
        int want_hid = buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x1124u) ||
                       buf_contains_u16_be(&pdu[5], (uint16_t)(plen - 5u), 0x0100u);
        uint16_t olen = 0u;
        full_list[olen++] = 0x36u;
        olen += 2u; /* reserve 16-bit len */
#if STADIA_XBOX_A2DP
        int want_audio = profile_has_audio(g_controller_profile) && pat_len > 0u &&
                         pat_len <= plen - 5u &&
                         (buf_contains_u16_be(&pdu[5], pat_len, 0x110bu) ||
                          buf_contains_u16_be(&pdu[5], pat_len, 0x110du) ||
                          buf_contains_u16_be(&pdu[5], pat_len, 0x0100u) ||
                          buf_contains_u16_be(&pdu[5], pat_len, 0x1002u));
        if (want_hid || (!want_pnp && !want_audio)) {
#else
        if (want_hid || !want_pnp) {
#endif
            olen += sdp_build_hid_record(&full_list[olen]);
        }
        if (want_pnp) {
            olen += sdp_build_pnp_record(&full_list[olen]);
        }
#if STADIA_XBOX_A2DP
        if (want_audio)
            olen += a2dp_sdp_record(&full_list[olen]);
#endif
        uint16_t inner = (uint16_t)(olen - 3u);
        full_list[1] = (uint8_t)(inner >> 8);
        full_list[2] = (uint8_t)(inner & 0xFFu);
        sdp_send_attr_chunk(hcid, 0x07u, tid_hi, tid_lo, full_list, olen, max_bytes, offset);
    }
}

static void hid_pack_sticks(uint8_t dst[6], const pro_input_t *in) {
    dst[0] = (uint8_t)(in->lx & 0xFFu);
    dst[1] = (uint8_t)(((in->lx >> 8) & 0x0Fu) | ((in->ly & 0x0Fu) << 4));
    dst[2] = (uint8_t)((in->ly >> 4) & 0xFFu);
    dst[3] = (uint8_t)(in->rx & 0xFFu);
    dst[4] = (uint8_t)(((in->rx >> 8) & 0x0Fu) | ((in->ry & 0x0Fu) << 4));
    dst[5] = (uint8_t)((in->ry >> 4) & 0xFFu);
}

static void hid_send_input_report(const pro_input_t *in) {
    if (!g_bt.l2cap_open[2] || g_bt.acl_in_flight >= 4u) {
        return;
    }
    uint16_t hcid = g_bt.l2cap_host_cid[2];
#if STADIA_A15
    if (g_controller_profile == PROFILE_DS && ds_fb.extended) {
        uint8_t p[79] = {0xa1};
        /* Real charge state from the same poll that feeds the Switch
         * battery byte: its 0x10 bit is charging/power-good, which also
         * means USB is attached for the connect-state byte. Previously
         * this always reported discharging with no USB. */
        int charging = (g_bt.battery_byte & 0x10u) != 0u;
        ds_input_full(in, p + 1, ds_battery_status(ble_battery(), charging),
                      charging ? 0x08u : 0u, ble_clock());
        hci_send_acl(hcid, p, 79);
        return;
    }
#endif
    if (g_controller_profile != PROFILE_SWITCH) {
        uint8_t pkt[18];
        uint8_t len = profile_bt_input_frame(in, pkt);
        hci_send_acl(hcid, pkt, len);
        return;
    }
    if (g_bt.report_mode == 0x30u) {
        uint8_t pkt[50];
        for (uint32_t i = 0u; i < sizeof(pkt); ++i) {
            pkt[i] = 0u;
        }
        pkt[0] = 0xA1u;
        pkt[1] = 0x30u;
        pkt[2] = g_bt.timer++;
        pkt[3] = g_bt.battery_byte;
        pkt[4] = in->btn_right;
        pkt[5] = switch_shared_byte(in->btn_shared);
        pkt[6] = in->btn_left;
        hid_pack_sticks(&pkt[7], in);
        pkt[13] = 0x08u; /* Vibrator input report ack */
        hci_send_acl(hcid, pkt, 50u);
    } else {
        /* 0x3F basic HID report (13 bytes with 0xA1 header) */
        uint8_t pkt[13];
        uint16_t btns = 0u;
        if (in->btn_right & (1u << 2))
            btns |= (1u << 0); /* B */
        if (in->btn_right & (1u << 3))
            btns |= (1u << 1); /* A */
        if (in->btn_right & (1u << 0))
            btns |= (1u << 2); /* Y */
        if (in->btn_right & (1u << 1))
            btns |= (1u << 3); /* X */
        if (in->btn_left & (1u << 6))
            btns |= (1u << 4); /* L */
        if (in->btn_right & (1u << 6))
            btns |= (1u << 5); /* R */
        if (in->btn_left & (1u << 7))
            btns |= (1u << 6); /* ZL */
        if (in->btn_right & (1u << 7))
            btns |= (1u << 7); /* ZR */
        if (in->btn_shared & (1u << 0))
            btns |= (1u << 8); /* Minus */
        if (in->btn_shared & (1u << 1))
            btns |= (1u << 9); /* Plus */
        if (in->btn_shared & (1u << 3))
            btns |= (1u << 10); /* L3 */
        if (in->btn_shared & (1u << 2))
            btns |= (1u << 11); /* R3 */
        if (in->btn_shared & (1u << 4))
            btns |= (1u << 12); /* Home */
        if (in->btn_shared & (1u << 5))
            btns |= (1u << 13); /* Capture */

        uint8_t hat = 8u;
        uint8_t d = in->btn_left & 0x0Fu;
        if (d == 0x02u)
            hat = 0u; /* Up */
        else if (d == 0x06u)
            hat = 1u; /* Up-Right */
        else if (d == 0x04u)
            hat = 2u; /* Right */
        else if (d == 0x05u)
            hat = 3u; /* Down-Right */
        else if (d == 0x01u)
            hat = 4u; /* Down */
        else if (d == 0x09u)
            hat = 5u; /* Down-Left */
        else if (d == 0x08u)
            hat = 6u; /* Left */
        else if (d == 0x0Au)
            hat = 7u; /* Up-Left */

        uint16_t lx16 = (uint16_t)(in->lx << 4);
        uint16_t ly16 = (uint16_t)((4095u - in->ly) << 4);
        uint16_t rx16 = (uint16_t)(in->rx << 4);
        uint16_t ry16 = (uint16_t)((4095u - in->ry) << 4);

        pkt[0] = 0xA1u;
        pkt[1] = 0x3Fu;
        pkt[2] = (uint8_t)(btns & 0xFFu);
        pkt[3] = (uint8_t)(btns >> 8);
        pkt[4] = hat;
        pkt[5] = (uint8_t)(lx16 & 0xFFu);
        pkt[6] = (uint8_t)(lx16 >> 8);
        pkt[7] = (uint8_t)(ly16 & 0xFFu);
        pkt[8] = (uint8_t)(ly16 >> 8);
        pkt[9] = (uint8_t)(rx16 & 0xFFu);
        pkt[10] = (uint8_t)(rx16 >> 8);
        pkt[11] = (uint8_t)(ry16 & 0xFFu);
        pkt[12] = (uint8_t)(ry16 >> 8);
        hci_send_acl(hcid, pkt, 13u);
    }
}

#if STADIA_A16
static uint8_t wired_switch_dispatch;
static void wired_switch_reply(const uint8_t *);
#endif
static void hid_send_subcmd_reply(uint8_t subcmd, uint8_t ack, const uint8_t *data, uint8_t dlen,
                                  const pro_input_t *in) {
    if (!g_bt.l2cap_open[2]
#if STADIA_A16
        && !wired_switch_dispatch
#endif
    ) {
        return;
    }
    uint8_t pkt[50];
    for (uint32_t i = 0u; i < sizeof(pkt); ++i) {
        pkt[i] = 0u;
    }
    pkt[0] = 0xA1u;
    pkt[1] = 0x21u;
    pkt[2] = g_bt.timer++;
#if STADIA_A16
    /* Wired replies carry the USB connection-info nibble, like the
     * wired 0x30 report; Bluetooth keeps it zero. */
    pkt[3] = wired_switch_dispatch ? switch_usb_battery_byte(g_bt.battery_byte)
                                   : g_bt.battery_byte;
#else
    pkt[3] = g_bt.battery_byte;
#endif
    pkt[4] = in->btn_right;
    pkt[5] = switch_shared_byte(in->btn_shared);
    pkt[6] = in->btn_left;
    hid_pack_sticks(&pkt[7], in);
    pkt[13] = 0x08u;
    pkt[14] = ack;
    pkt[15] = subcmd;
    for (uint8_t i = 0u; i < dlen && (16u + i) < 50u; ++i) {
        pkt[16u + i] = data[i];
    }
#if STADIA_A16
    if (wired_switch_dispatch) {
        wired_switch_reply(pkt + 1);
        return;
    }
#endif
    hci_send_acl(g_bt.l2cap_host_cid[2], pkt, 50u);
}

/* Returns a HOST_LOG_* result: rejected, accepted without a motor
 * command, or accepted with the motors left nonzero/zero. */
static int hid_handle_output_apply(const uint8_t *data, uint16_t len, const pro_input_t *in) {
    if (STADIA_DS_PC && g_controller_profile == PROFILE_DS) {
#if STADIA_A15
        if (len > 1 && (data[0] == 0xa2 || data[0] == 0x52))
            return ds_output(data + 1, len - 1);
#endif
        return HOST_LOG_REJECTED;
    }
    if (g_controller_profile != PROFILE_SWITCH) {
        uint8_t left, right;
        int valid = 0;
        if (len >= 1u) {
            valid = g_controller_profile == PROFILE_STADIA
                        ? profile_stadia_rumble(data + 1, len - 1u, &left, &right)
                        : profile_bt_rumble(data + 1, len - 1u, &left, &right);
        }
        if (!valid)
            return HOST_LOG_REJECTED;
        bt_set_rumble(left, right);
        return host_log_result_motor();
    }
    if (len < 11u) {
        return HOST_LOG_REJECTED;
    }
    /* Output report: [0xA2 or 0x52, report_id, timer, rumble[8], (subcmd, args...)] */
    uint8_t rpt_id = data[1];
    if (switch_output_is_rumble_only(rpt_id)) {
        uint8_t l, r;
        switch_rumble_decode(&data[3], &l, &r);
        bt_set_rumble(g_bt.rumble_enabled ? l : 0u, g_bt.rumble_enabled ? r : 0u);
        return host_log_result_motor();
    }
    if (rpt_id != 0x01u || len < 12u) {
        return HOST_LOG_REJECTED;
    }
    uint8_t subcmd = data[11];
    const uint8_t *args = &data[12];
    uint16_t alen = (uint16_t)(len - 12u);
    /* Apply 0x48 before this packet's rumble bytes: a host may enable
     * vibration and request an effect in the same packet. */
    if (subcmd == 0x48u && alen >= 1u) {
        g_bt.rumble_enabled = (args[0] != 0u) ? 1u : 0u;
    }
    /* Neutral rumble bytes in a subcommand packet are "no update", not a
     * stop: SDL/Chromium fill them with neutral data, and applying them
     * clipped any active 0x10 effect whenever a subcommand interleaved. */
    uint8_t l, r;
    int motor_applied = 0;
    if (switch_rumble_decode(&data[3], &l, &r)) {
        bt_set_rumble(g_bt.rumble_enabled ? l : 0u, g_bt.rumble_enabled ? r : 0u);
        motor_applied = 1;
    } else if (subcmd == 0x48u && !g_bt.rumble_enabled) {
        bt_set_rumble(0u, 0u);
        motor_applied = 1;
    }

    if (subcmd == 0x01u) {
        /* Bluetooth manual pairing */
        uint8_t d[1] = {0x03u};
        hid_send_subcmd_reply(subcmd, 0x81u, d, 1u, in);
    } else if (subcmd == 0x02u) {
        /* Request device info: Pro Controller (0x03), fw 9.99, MAC.
         * Genuine pads report 4.x; 9.99 is above every release so the
         * console/host never offers a controller update (decimal
         * major/minor bytes here, not BCD). */
        uint8_t d[12] = {
            0x09u,           0x63u, /* fw 9.99 */
            0x03u,           0x02u, /* Pro Controller */
            g_bt.bd_addr[5], g_bt.bd_addr[4], g_bt.bd_addr[3], g_bt.bd_addr[2],
            g_bt.bd_addr[1], g_bt.bd_addr[0], 0x01u,           0x01u /* Use SPI colors */
        };
        hid_send_subcmd_reply(subcmd, 0x82u, d, 12u, in);
    } else if (subcmd == 0x03u && alen >= 1u) {
        /* Set input report mode */
        g_bt.report_mode = args[0];
        hid_send_subcmd_reply(subcmd, 0x80u, 0, 0u, in);
    } else if (subcmd == 0x04u) {
        /* Trigger buttons elapsed time */
        uint8_t d[14] = {0};
        hid_send_subcmd_reply(subcmd, 0x83u, d, 14u, in);
    } else if (subcmd == 0x10u && alen >= 5u) {
        /* SPI flash read */
        uint32_t addr = (uint32_t)args[0] | ((uint32_t)args[1] << 8) | ((uint32_t)args[2] << 16) |
                        ((uint32_t)args[3] << 24);
        uint8_t rlen = args[4];
        if (rlen > 29u)
            rlen = 29u;
        uint8_t d[34];
        d[0] = args[0];
        d[1] = args[1];
        d[2] = args[2];
        d[3] = args[3];
        d[4] = rlen;
        /* Emulated SPI flash image (serial, device type, IMU and stick
         * factory calibration, colors, stick parameters) lives in
         * switch_pro.h so host tests can decode it the way SDL does. */
        for (uint8_t i = 0u; i < rlen; ++i)
            d[5u + i] = switch_spi_byte(addr + i, g_bt.bd_addr);
        hid_send_subcmd_reply(subcmd, 0x90u, d, (uint8_t)(5u + rlen), in);
    } else if (subcmd == 0x30u && alen >= 1u) {
        g_bt.player_leds = args[0];
        profile_player_set(profile_player_from_switch_mask(args[0]));
        hid_send_subcmd_reply(subcmd, 0x80u, 0, 0u, in);
    } else if (subcmd == 0x31u) {
        /* Get player lights: ACK 0xB0 plus the 0x30-format byte. The
         * generic 0x80 ACK with no data made hosts that read the lights
         * back (SDL does on init) wait on a reply that never parses. */
        uint8_t d[1] = {g_bt.player_leds};
        hid_send_subcmd_reply(subcmd, 0xB0u, d, 1u, in);
    } else if (subcmd == 0x50u) {
        /* Get regulated voltage: ACK 0xD0 plus a little-endian uint16
         * on the documented 0x0528..0x0690 curve, derived from the
         * battery level we already report. */
        uint16_t v = switch_regulated_voltage(g_bt.battery_byte);
        uint8_t d[2] = {(uint8_t)v, (uint8_t)(v >> 8)};
        hid_send_subcmd_reply(subcmd, 0xD0u, d, 2u, in);
    } else if (subcmd == 0x20u || subcmd == 0x21u) {
        /* NFC/IR MCU reset / set MCU configuration: a Pro Controller
         * has no NFC/IR MCU to configure, but the genuine reply shape
         * is ACK 0xA0 plus 34 data bytes (nxbt answers the same way);
         * a bare 0x80 ACK stalls hosts that walk the MCU init. */
        uint8_t d[34] = {0};
        hid_send_subcmd_reply(subcmd, 0xA0u, d, 34u, in);
    } else if (subcmd == 0x48u && alen >= 1u) {
        /* Enable/disable vibration; applied above, before rumble bytes.
         * ACK stays 0x80: that is the plain no-data ACK in dekuNukem's
         * subcommand notes, and 0x82 is the device-info (0x02) ACK, not
         * a vibration one. */
        hid_send_subcmd_reply(subcmd, 0x80u, 0, 0u, in);
    } else {
        /* Generic ACK for 0x08, 0x38, 0x40, etc. */
        hid_send_subcmd_reply(subcmd, 0x80u, 0, 0u, in);
    }
    return motor_applied ? host_log_result_motor() : HOST_LOG_ACCEPTED;
}

/* Log every Bluetooth host output report. The wired Switch path reuses
 * this handler with a synthetic 0xA2 frame; that packet is logged by
 * wired_output() with its USB transport instead, so skip it here. */
static int hid_handle_output(const uint8_t *data, uint16_t len, const pro_input_t *in) {
    int result = hid_handle_output_apply(data, len, in);
#if STADIA_A16
    if (!wired_switch_dispatch)
#endif
        host_log_add(HOST_LOG_BLUETOOTH,
                     (g_xbox_ble && g_controller_profile == PROFILE_STADIA_BLE)
                         ? PROFILE_XBOX
                         : g_controller_profile,
                     (uint8_t)result, data, len);
    return result;
}

#if STADIA_XBOX_A2DP
static void l2cap_handle_sig_one(const uint8_t *sig, uint16_t slen) {
#else
static void l2cap_handle_sig(const uint8_t *sig, uint16_t slen) {
#endif
    if (slen < 4u) {
        return;
    }
    uint8_t code = sig[0];
    uint8_t id = sig[1];
    uint16_t len = (uint16_t)sig[2] | ((uint16_t)sig[3] << 8);
    const uint8_t *p = &sig[4];
    if (4u + len > slen) {
        return;
    }

    if (code == 0x02u && len >= 4u) {
        /* L2CAP_Connection_Request: psm, scid */
        uint16_t psm = (uint16_t)p[0] | ((uint16_t)p[1] << 8);
        uint16_t scid = (uint16_t)p[2] | ((uint16_t)p[3] << 8);
        int idx = -1;
        if (psm == 0x0001u)
            idx = 0;
        else if (psm == 0x0011u)
            idx = 1;
        else if (psm == 0x0013u)
            idx = 2;
#if STADIA_XBOX_A2DP
        else if (psm == 0x19u && profile_has_audio(g_controller_profile)) {
#if STADIA_JACK_ROUTE
            if (audio_route_jack_present()) {
#endif
                if (!g_bt.l2cap_open[3])
                    idx = 3;
                else if (!g_bt.l2cap_open[4] && g_a2dp.state == A2DP_OPEN)
                    idx = 4;
#if STADIA_JACK_ROUTE
            }
#endif
        }
#endif

        uint8_t rsp[8];
        if (idx >= 0) {
            if (idx == 1 || idx == 2) {
                /* Host initiated HID channel directly -> yield active initiator state */
                g_bt.reconn_state = 0u;
            }
            uint16_t dcid = (uint16_t)(0x0040u + (uint16_t)idx);
            g_bt.l2cap_host_cid[idx] = scid;
            g_bt.l2cap_open[idx] = 1u;
            g_bt.l2cap_cfg_rx[idx] = 0u;
            g_bt.l2cap_cfg_tx[idx] = 0u;
#if STADIA_XBOX_A2DP
            if (idx == 3) {
#if !STADIA_JACK_ROUTE
                g_a2dp.signal_cid = scid;
#endif
            }
            if (idx == 4)
                g_a2dp.media_cid = 0;
#endif
            rsp[0] = (uint8_t)(dcid & 0xFFu);
            rsp[1] = (uint8_t)(dcid >> 8);
            rsp[2] = (uint8_t)(scid & 0xFFu);
            rsp[3] = (uint8_t)(scid >> 8);
            rsp[4] = 0x00u;
            rsp[5] = 0x00u; /* Success */
            rsp[6] = 0x00u;
            rsp[7] = 0x00u;
            l2cap_send_sig(0x03u, id, rsp, 8u);
            l2cap_send_config_req(scid);
        } else {
            rsp[0] = 0x00u;
            rsp[1] = 0x00u;
            rsp[2] = (uint8_t)(scid & 0xFFu);
            rsp[3] = (uint8_t)(scid >> 8);
            rsp[4] = 0x02u;
            rsp[5] = 0x00u; /* PSM not supported */
            rsp[6] = 0x00u;
            rsp[7] = 0x00u;
            l2cap_send_sig(0x03u, id, rsp, 8u);
        }
    } else if (code == 0x03u && len >= 8u) {
        /* L2CAP_Connection_Response (for controller-initiated HID Control / Interrupt) */
        uint16_t dcid = (uint16_t)p[0] | ((uint16_t)p[1] << 8);
        uint16_t scid = (uint16_t)p[2] | ((uint16_t)p[3] << 8);
        uint16_t res = (uint16_t)p[4] | ((uint16_t)p[5] << 8);
        if (res == 0x0001u) {
            /* Connection Pending (host security check in progress) -> wait for final 0x03 */
            return;
        }
#if STADIA_JACK_ROUTE
        if (scid == 0x43u || scid == 0x44u) {
            unsigned idx = scid - 0x40u;
            if (res != 0u || dcid < 0x40u || !audio_route_jack_present()) {
                audio_route_fail();
                return;
            }
            g_bt.l2cap_host_cid[idx] = dcid;
            g_bt.l2cap_open[idx] = 1;
            g_bt.l2cap_cfg_rx[idx] = g_bt.l2cap_cfg_tx[idx] = 0;
            l2cap_send_config_req(dcid);
            return;
        }
#endif
        if (res == 0x0000u && (scid == 0x0041u || scid == 0x0042u)) {
            uint32_t idx = (uint32_t)(scid - 0x0040u);
            g_bt.l2cap_host_cid[idx] = dcid;
            g_bt.l2cap_open[idx] = 1u;
            g_bt.l2cap_cfg_rx[idx] = 0u;
            g_bt.l2cap_cfg_tx[idx] = 0u;
            l2cap_send_config_req(dcid);
        } else {
            g_bt.reconn_state = 0u;
        }
    } else if (code == 0x04u && len >= 4u) {
        /* L2CAP_Configuration_Request -> Reply Success */
        uint16_t dcid = (uint16_t)p[0] | ((uint16_t)p[1] << 8);
        uint16_t flags = (uint16_t)p[2] | ((uint16_t)p[3] << 8);
        uint16_t scid = dcid;
        int open_intr_next = 0;
#if STADIA_XBOX_A2DP
        if (dcid == 0x43u || dcid == 0x44u) {
            uint16_t at = 4u;
            while (at < len) {
                if ((uint16_t)(len - at) < 2u)
                    return;
                uint8_t type = p[at], size = p[at + 1];
                if ((uint16_t)(len - at - 2u) < size)
                    return;
                if ((type & 0x7fu) == 4u && size >= 1u && p[at + 2] != 0u) {
                    uint8_t basic[] = {0, 0, 0, 0, 1, 0, 4, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0};
                    uint16_t host = g_bt.l2cap_host_cid[dcid - 0x40u];
                    basic[0] = (uint8_t)host;
                    basic[1] = (uint8_t)(host >> 8);
                    l2cap_send_sig(5u, id, basic, sizeof(basic));
                    return;
                }
                if ((type & 0x7fu) != 1u && (type & 0x7fu) != 2u && (type & 0x7fu) != 4u &&
                    !(type & 0x80u)) {
                    uint8_t reject[] = {0, 0, 0, 0, 3, 0};
                    uint16_t host = g_bt.l2cap_host_cid[dcid - 0x40u];
                    reject[0] = (uint8_t)host;
                    reject[1] = (uint8_t)(host >> 8);
                    l2cap_send_sig(5u, id, reject, sizeof(reject));
                    return;
                }
                at = (uint16_t)(at + size + 2u);
            }
        }
#endif
        if (dcid >= 0x0040u && dcid < 0x0040u + BT_CHANNELS) {
            uint32_t idx = (uint32_t)(dcid - 0x0040u);
            scid = g_bt.l2cap_host_cid[idx];
            if ((flags & 1u) == 0u) {
                g_bt.l2cap_cfg_rx[idx] = 1u;
                if (idx == 1u && g_bt.reconn_state == 4u && g_bt.l2cap_cfg_rx[1] &&
                    g_bt.l2cap_cfg_tx[1] && !g_bt.l2cap_open[2]) {
                    open_intr_next = 1;
                }
                if (g_bt.l2cap_cfg_rx[2] && g_bt.l2cap_cfg_tx[2]) {
                    g_bt.hid_ready = 1u;
                    g_bt.reconn_state = 0u;
                }
            }
#if STADIA_XBOX_A2DP
            if (idx == 3u && g_bt.l2cap_cfg_rx[3] && g_bt.l2cap_cfg_tx[3])
                g_a2dp.signal_cid = g_bt.l2cap_host_cid[3];
            if (idx == 4u && g_bt.l2cap_cfg_rx[4] && g_bt.l2cap_cfg_tx[4])
                g_a2dp.media_cid = g_bt.l2cap_host_cid[4];
#endif
        }
        uint8_t rsp[26];
        uint16_t opt_len = (len > 4u) ? (uint16_t)(len - 4u) : 0u;
        if (opt_len > 20u) {
            opt_len = 20u;
        }
        rsp[0] = (uint8_t)(scid & 0xFFu);
        rsp[1] = (uint8_t)(scid >> 8);
        rsp[2] = 0x00u;
        rsp[3] = 0x00u;
        rsp[4] = 0x00u;
        rsp[5] = 0x00u; /* Success */
        for (uint16_t i = 0u; i < opt_len; ++i) {
            rsp[6u + i] = p[4u + i];
        }
        l2cap_send_sig(0x05u, id, rsp, (uint16_t)(6u + opt_len));
        if (open_intr_next) {
            g_bt.reconn_state = 5u;
            l2cap_send_conn_req(0x0013u, 0x0042u);
        }
    } else if (code == 0x05u && len >= 6u) {
        /* L2CAP_Configuration_Response */
        uint16_t scid = (uint16_t)p[0] | ((uint16_t)p[1] << 8);
        uint16_t flags = (uint16_t)p[2] | ((uint16_t)p[3] << 8);
        uint16_t res = (uint16_t)p[4] | ((uint16_t)p[5] << 8);
        if (res == 0u && (flags & 1u) == 0u && scid >= 0x0040u && scid < 0x0040u + BT_CHANNELS) {
            uint32_t idx = (uint32_t)(scid - 0x0040u);
            g_bt.l2cap_cfg_tx[idx] = 1u;
#if STADIA_XBOX_A2DP
            if (idx == 3u && g_bt.l2cap_cfg_rx[3] && g_bt.l2cap_cfg_tx[3])
                g_a2dp.signal_cid = g_bt.l2cap_host_cid[3];
            if (idx == 4u && g_bt.l2cap_cfg_rx[4] && g_bt.l2cap_cfg_tx[4])
                g_a2dp.media_cid = g_bt.l2cap_host_cid[4];
#endif
            if (idx == 1u && g_bt.reconn_state == 4u && g_bt.l2cap_cfg_rx[1] &&
                g_bt.l2cap_cfg_tx[1] && !g_bt.l2cap_open[2]) {
                g_bt.reconn_state = 5u;
                l2cap_send_conn_req(0x0013u, 0x0042u);
            }
            if (g_bt.l2cap_cfg_rx[2] && g_bt.l2cap_cfg_tx[2]) {
                g_bt.hid_ready = 1u;
                g_bt.reconn_state = 0u;
            }
        }
    } else if (code == 0x06u && len >= 4u) {
        /* L2CAP_Disconnection_Request */
        uint16_t dcid = (uint16_t)p[0] | ((uint16_t)p[1] << 8);
        uint16_t scid = (uint16_t)p[2] | ((uint16_t)p[3] << 8);
        if (dcid >= 0x0040u && dcid < 0x0040u + BT_CHANNELS) {
            uint32_t idx = (uint32_t)(dcid - 0x0040u);
            g_bt.l2cap_open[idx] = 0u;
            g_bt.l2cap_cfg_rx[idx] = 0u;
            g_bt.l2cap_cfg_tx[idx] = 0u;
            if (dcid == 0x0042u) {
                g_bt.hid_ready = 0u;
            }
#if STADIA_XBOX_A2DP
            if (idx >= 3u) {
                a2dp_clear_stream();
                if (idx == 3u) {
                    g_a2dp.signal_cid = 0;
                    g_a2dp.state = A2DP_IDLE;
                } else {
                    g_a2dp.media_cid = 0;
                    if (g_a2dp.state > A2DP_CONFIGURED)
                        g_a2dp.state = A2DP_CONFIGURED;
                }
            }
#endif
        }
        uint8_t rsp[4] = {p[0], p[1], p[2], p[3]};
        (void)scid;
        l2cap_send_sig(0x07u, id, rsp, 4u);
    } else if (code == 0x0Au && len >= 2u) {
        /* L2CAP_Information_Request */
        uint16_t itype = (uint16_t)p[0] | ((uint16_t)p[1] << 8);
        if (itype == 0x0002u) {
            uint8_t rsp[8] = {p[0], p[1], 0x00u, 0x00u, 0x80u, 0x00u, 0x00u, 0x00u};
            l2cap_send_sig(0x0Bu, id, rsp, 8u);
        } else if (itype == 0x0003u) {
            uint8_t rsp[12] = {p[0],  p[1],  0x00u, 0x00u, 0x02u, 0x00u,
                               0x00u, 0x00u, 0x00u, 0x00u, 0x00u, 0x00u};
            l2cap_send_sig(0x0Bu, id, rsp, 12u);
        } else {
            uint8_t rsp[4] = {p[0], p[1], 0x01u, 0x00u}; /* Not supported */
            l2cap_send_sig(0x0Bu, id, rsp, 4u);
        }
    }
}

#if STADIA_XBOX_A2DP
static void l2cap_handle_sig(const uint8_t *sig, uint16_t n) {
    while (n >= 4u) {
        uint16_t bytes = (uint16_t)sig[2] | ((uint16_t)sig[3] << 8);
        if ((uint32_t)bytes + 4u > n)
            return;
        l2cap_handle_sig_one(sig, (uint16_t)(bytes + 4u));
        sig += bytes + 4u;
        n = (uint16_t)(n - bytes - 4u);
    }
}
#endif

static void bt_dispatch_l2cap(uint16_t cid, const uint8_t *payload, uint16_t l2_len,
                              const pro_input_t *in) {
#if STADIA_BLE_PROFILE
    if (g_controller_profile == PROFILE_STADIA_BLE) {
        if (cid == 4u)
            ble_att(payload, l2_len);
        else if (cid == 6u)
            ble_smp(payload, l2_len);
        return;
    }
#endif
#if STADIA_XBOX_A2DP
    ++g_audio_rx_l2;
    g_audio_rx_last_cid = cid;
    g_audio_rx_last_length = l2_len;
    if (cid == 0x44u)
        ++g_audio_rx_media;
    if (cid >= 0x43u && cid <= 0x44u &&
        !(profile_has_audio(g_controller_profile) && g_bt.l2cap_cfg_rx[cid - 0x40u] &&
          g_bt.l2cap_cfg_tx[cid - 0x40u]))
        ++g_audio_rx_unrouted;
    if (cid > 0x44u)
        ++g_audio_rx_unrouted;
#endif
    if (cid == 0x0001u) {
        l2cap_handle_sig(payload, l2_len);
    } else if (cid == 0x0040u) {
        sdp_handle_pdu(payload, l2_len);
#if STADIA_XBOX_A2DP
    } else if (cid == 0x43u && profile_has_audio(g_controller_profile) && g_bt.l2cap_cfg_rx[3] &&
               g_bt.l2cap_cfg_tx[3]) {
        a2dp_signal(payload, l2_len);
    } else if (cid == 0x44u && profile_has_audio(g_controller_profile) && g_bt.l2cap_cfg_rx[4] &&
               g_bt.l2cap_cfg_tx[4]) {
        a2dp_media(payload, l2_len);
#endif
    } else if (cid == 0x0041u && l2_len >= 1u) {
        /* HID Control (0x5x SET_REPORT, 0x7x SET_PROTOCOL, 0x1x HID_CONTROL, 0x6x GET_PROTOCOL) */
        uint8_t hdr_type = (uint8_t)(payload[0] & 0xF0u);
        if (hdr_type == 0x40u && g_controller_profile != PROFILE_SWITCH) {
#if STADIA_A15
            if (g_controller_profile == PROFILE_DS && (payload[0] & 3) == 3 && l2_len >= 2) {
                uint8_t p[65] = {0xa3};
                unsigned size = ds_feature(payload[1], g_bt.bd_addr, p + 1);
                if (size) {
                    unsigned send = size + 1;
                    if ((payload[0] & 8) && l2_len >= 4) {
                        unsigned limit = ble_u16(payload + 2);
                        if (send > limit + 1)
                            send = limit + 1;
                    }
                    hci_send_acl(g_bt.l2cap_host_cid[1], p, send);
                    return;
                }
            }
#endif
            if ((payload[0] & 3u) == 1u && l2_len >= 2u &&
                payload[1] == profile_input_id(g_controller_profile)) {
                uint8_t packet[18];
                uint8_t len = profile_bt_input_frame(in, packet);
                hci_send_acl(g_bt.l2cap_host_cid[1], packet, len);
            } else {
                uint8_t error = 0x02u; /* ERR_INVALID_REPORT_ID */
                hci_send_acl(g_bt.l2cap_host_cid[1], &error, 1u);
            }
        } else if (hdr_type == 0x50u) {
            hid_handle_output(payload, l2_len, in);
            uint8_t ack = 0x00u;
            hci_send_acl(g_bt.l2cap_host_cid[1], &ack, 1u);
        } else if (hdr_type == 0x70u || hdr_type == 0x10u || hdr_type == 0x00u) {
            uint8_t ack = 0x00u; /* HANDSHAKE_SUCCESS */
            hci_send_acl(g_bt.l2cap_host_cid[1], &ack, 1u);
        } else if (hdr_type == 0x60u) {
            uint8_t proto[2] = {0xA0u, 0x01u}; /* Report Protocol */
            hci_send_acl(g_bt.l2cap_host_cid[1], proto, 2u);
        }
    } else if (cid == 0x0042u) {
        /* HID Interrupt Output Report (0xA2 ...) */
        if (l2_len >= 2u && payload[0] == 0xA2u) {
            hid_handle_output(payload, l2_len, in);
        }
    }
}

static void bt_handle_acl(const uint8_t *acl, uint32_t len, const pro_input_t *in) {
    if (len < 4u) {
        return;
    }
#if STADIA_XBOX_A2DP
    ++g_audio_rx_acl;
    if (!g_bt.connected ||
        (((uint16_t)acl[0] | ((uint16_t)(acl[1] & 15u) << 8)) != g_bt.acl_handle) ||
        ((uint32_t)((uint16_t)acl[2] | ((uint16_t)acl[3] << 8)) != len - 4u)) {
        ++g_audio_rx_rejected;
        return;
    }
#endif
    uint8_t pb = (uint8_t)((acl[1] >> 4) & 0x03u);
    if (pb == 0x01u) {
        /* Continuation fragment */
        if (g_bt.reasm_expect == 0u) {
            return;
        }
        uint32_t frag_len = len - 4u;
        if ((uint32_t)g_bt.reasm_len + frag_len > sizeof(g_acl_reasm)) {
            g_bt.reasm_expect = 0u;
            g_bt.reasm_len = 0u;
            return;
        }
        for (uint32_t i = 0u; i < frag_len; ++i) {
            g_acl_reasm[g_bt.reasm_len++] = acl[4u + i];
        }
        if (g_bt.reasm_len >= g_bt.reasm_expect) {
            uint16_t cid = g_bt.reasm_cid;
            uint16_t l2_len = g_bt.reasm_expect;
            g_bt.reasm_expect = 0u;
            g_bt.reasm_len = 0u;
            bt_dispatch_l2cap(cid, g_acl_reasm, l2_len, in);
        }
        return;
    }

    /* Start fragment (PB=10b or PB=00b) */
    g_bt.reasm_expect = 0u;
    g_bt.reasm_len = 0u;
    if (len < 8u) {
        return;
    }
    uint16_t l2_len = (uint16_t)acl[4] | ((uint16_t)acl[5] << 8);
    uint16_t cid = (uint16_t)acl[6] | ((uint16_t)acl[7] << 8);
    const uint8_t *payload = &acl[8];
    uint32_t avail = len - 8u;
    if (avail >= l2_len) {
        bt_dispatch_l2cap(cid, payload, l2_len, in);
    } else if (l2_len <= sizeof(g_acl_reasm)) {
        g_bt.reasm_cid = cid;
        g_bt.reasm_expect = l2_len;
        g_bt.reasm_len = (uint16_t)avail;
        for (uint32_t i = 0u; i < avail; ++i) {
            g_acl_reasm[i] = payload[i];
        }
    }
}

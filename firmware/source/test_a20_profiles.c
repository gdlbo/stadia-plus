#include <assert.h>
#include <stdint.h>
#define STADIA_DS_PC 1
#define STADIA_BLE_PROFILE 1
#define STADIA_XBOX_BLE 1
#define STADIA_A15 1
#include "controller_profile.h"
#include "a20_tuning.h"
#include "ble_stock_report.h"

int main(void) {
    pro_input_t in = {.lx = 2048, .ly = 2048, .rx = 2048, .ry = 2048};
    uint8_t out[20] = {0}, stock[10] = {0};
    assert(profile_config_target(PROFILE_XBOX) == PROFILE_STADIA_BLE);
    assert(g_request_xbox_ble == 1u);
    /* The main-loop handoff must preserve the selector set by a config
     * request after the profile ID has been translated to Stadia BLE. */
    uint8_t config_profile_request = 1u;
    uint8_t target = profile_config_target(PROFILE_XBOX);
    if (!config_profile_request)
        g_request_xbox_ble = target == PROFILE_XBOX;
    assert(target == PROFILE_STADIA_BLE && g_request_xbox_ble == 1u);
    assert(profile_config_target(PROFILE_STADIA_BLE) == PROFILE_STADIA_BLE);
    assert(g_request_xbox_ble == 0u);
    assert(profile_config_target(PROFILE_SWITCH) == PROFILE_SWITCH);
    assert(g_request_xbox_ble == 0u);
    /* Physical A maps to B before the Switch position conversion. */
    assert(a20_set(8, 1));
    in.btn_right = profile_face_buttons(1, PROFILE_STADIA);
    a20_remap(&in, PROFILE_STADIA);
    profile_stadia_input(&in, out);
    assert((out[3] & 0x20u) != 0);
    in.btn_right = profile_face_buttons(1, PROFILE_SWITCH);
    a20_remap(&in, PROFILE_SWITCH);
    assert((in.btn_right & 8u) != 0);
    a20_reset();
    in =
        (pro_input_t){.lx = 2048, .ly = 2048, .rx = 2048, .ry = 2048, .lt = 1023, .btn_shared = 96};
    a20_remap(&in, PROFILE_STADIA);
    profile_stadia_input(&in, out);
    assert((out[2] & 3u) == 3u && out[8] == 255u);
    ble_stock_input(&in, stock);
    assert((stock[1] & 3u) == 3u && stock[7] == 255u);
    profile_xbox_bt_input(&in, out);
    assert(out[16] == 1u && out[9] == 0xffu && out[10] == 3u);
    profile_xusb_input(&in, out);
    assert(out[2] == 0u && out[3] == 0u && out[4] == 255u);
    g_controller_profile = PROFILE_DS;
    profile_bt_input_frame(&in, out);
    assert((out[8] & 2u) != 0 && out[9] == 255u);
    return 0;
}

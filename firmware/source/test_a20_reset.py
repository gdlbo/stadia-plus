"""Exercise the production factory-reset case and main-loop center update."""
from pathlib import Path
import re
import subprocess
import tempfile

here = Path(__file__).resolve().parent
source = (here / "main.c").read_text(encoding="utf-8")


def find(pattern, start=0):
    """Whitespace-insensitive anchor lookup (survives clang-format)."""
    match = re.search(pattern, source[start:])
    assert match, pattern
    return start + match.start()


start = find(r"case\s+0x06u\s*:\s*\{\s*/\*\s*RESET_DEFAULTS\s*\*/")
case = source[start:find(r"case\s+0x0Au\s*:", start)]
start = find(r"if\s*\(\s*g_a20_reset_centers\s*\)\s*\{")
hook = source[start:find(r"#endif\s*\n\s*hall_probe_poll\s*\(\s*\)\s*;", start)]
test = r'''
#include <stdint.h>
#include <assert.h>
#define STADIA_A20 1
#define STADIA_BLE_PROFILE 1
#define STADIA_DS_PC 1
#define STADIA_XBOX_BLE 1
#define STADIA_A15 1
#include "controller_profile.h"
#include "a20_tuning.h"
#include "macro.h"
static macro_slot_t g_macro_slots[MACRO_SLOTS];
static macro_state_t g_macro_state={.active=1};
static uint8_t g_macro_led=1;
static uint8_t a20_tuning_profile(uint8_t p,uint8_t x){(void)p;(void)x;return 0;}
static uint8_t g_led_level=4,g_req_led_level,g_stick_center_calibrated;
static uint8_t g_stick_calibrating,g_a20_cal_request,g_a20_reset_centers;
static uint16_t g_stick_center_cal[4],g_a20_adc_baseline[4];
static volatile uint8_t g_usb_restart_req;
static volatile uint16_t g_usb_restart_wait;
static int g_hid_profile_req,erase_result; static uint8_t status;
static int nvm_erase_sector(void){return erase_result;}
static struct {
    uint8_t profile_v2_tail[84]; uint8_t macro_tail[1336];
    uint32_t profile_v2_magic; uint8_t profile_v2_version, profile_v2_size, profile_v2_pad[2];
    uint8_t profile_v2[5][A20_V2_SIZE]; uint32_t profile_v2_crc;
    uint32_t macro_magic; uint8_t macro_version, macro_pad[3];
    macro_slot_t macros[MACRO_SLOTS];
} g_nvm;
static void hid_cfg_reply(uint8_t op,const uint8_t *data,uint8_t len,uint8_t s)
{(void)op;(void)data;(void)len;status=s;}
static void reset_command(void){uint8_t op=6;switch(op){
''' + case + r'''
}}
static void main_iteration(uint16_t idle_sticks[6]) {
    uint32_t calibration_chord_at=9,last_led_state=0;
''' + hook + r'''
    (void)calibration_chord_at;(void)last_led_state;
}
int main(void){
    uint16_t idle[6]={100,200,300,400,500,600};
    a20_capture_baseline(g_a20_adc_baseline,idle);
    for(unsigned i=0;i<4;i++) g_stick_center_cal[i]=(uint16_t)(2000+i);
    g_stick_center_calibrated=1;
    a20_restore_centers(idle,g_stick_center_cal,1); /* loaded calibration */
    g_options=STADIA_OPT_BATTERY_ALERT | STADIA_OPT_DEBUG;
    g_macro_slots[1].step_count=3;g_macro_slots[1].flags=MACRO_FLAG_ENABLED;
    g_stick_calibrating=1;g_a20_cal_request=1;erase_result=-1;
    reset_command();main_iteration(idle);
    assert(status==5 && idle[0]==2000 && g_stick_center_calibrated && g_stick_calibrating);
    assert((g_options & STADIA_OPT_DEBUG) && !g_usb_restart_req && !g_usb_restart_wait);
    assert(g_macro_slots[1].step_count==3); /* failed erase keeps macros */
    erase_result=0;reset_command();main_iteration(idle);
    assert(status==0 && !g_stick_center_calibrated && !g_stick_calibrating && !g_a20_cal_request);
    assert(g_options==STADIA_OPT_BATTERY_ALERT && g_usb_restart_req==1u && g_usb_restart_wait==400u);
    assert(idle[0]==100 && idle[3]==400 && idle[4]==500 && g_stick_center_cal[2]==300);
    assert(g_macro_slots[1].step_count==0 && !g_macro_slots[1].flags && g_macro_state.active==-1 && !g_macro_led);
    assert(macro_slot_valid(&g_macro_slots[1]));
    uint16_t wake[6]={111,222,333,444,555,666};
    a20_capture_baseline(g_a20_adc_baseline,wake); /* fresh STOP-wake baseline */
    for(unsigned i=0;i<4;i++)g_stick_center_cal[i]=(uint16_t)(1800+i);
    g_stick_center_calibrated=1;a20_restore_centers(wake,g_stick_center_cal,1);
    g_usb_restart_req=0;g_usb_restart_wait=0;
    reset_command();main_iteration(wake);
    assert(wake[0]==111 && wake[2]==333 && g_stick_center_cal[3]==444 && wake[4]==555);
    assert(!g_usb_restart_req && !g_usb_restart_wait);
    return 0;
}
'''
with tempfile.TemporaryDirectory() as d:
    c, exe = Path(d) / "reset.c", Path(d) / "reset"
    c.write_text(test, encoding="utf-8")
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Wno-unused-function", "-Wno-unused-variable", "-I", str(here), str(c), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("A20 factory reset baseline restoration passed")

"""Host-test the production A20 command gates using mocked connection state."""
from pathlib import Path
import subprocess
import tempfile

here = Path(__file__).resolve().parent
src = (here / "main.c").read_text(encoding="utf-8")
start = src.index("static int a20_cfg_ble_paired(void)")
helpers = src[start:src.index("\n#endif", src.index("static int a20_has_pending_changes(void)", start))]

def case(op, next_op):
    start = src.index(f"    case 0x{op}u:")
    return src[start:src.index(f"    case 0x{next_op}u:", start)]

cases = case("21", "22") + case("22", "23") + case("24", "25")
start = src.index("    case 0x25u:")
cases += src[start:src.index("\n#endif", start)]
start = src.index("    case 0x05u: { /* SAVE */")
cases += src[start:src.index("    case 0x06u:", start)]
test = r'''
#include <stdint.h>
#include <assert.h>
#include <string.h>
#define STADIA_A20 1
#define STADIA_BLE_PROFILE 1
#define STADIA_DS_PC 1
#define STADIA_XBOX_BLE 1
#define STADIA_A15 1
#include "controller_profile.h"
#include "host_log.h"
#include "a20_tuning.h"
#include "macro.h"
static macro_slot_t g_macro_slots[MACRO_SLOTS];
static macro_state_t g_macro_state={.active=-1};
static int macro_locked(void){return 0;}
#define HID_CFG_STATUS_LOCKED 8u
static struct { uint8_t connected,encrypted,type,peer[6],cfg_retained_bond; } g_ble;
static struct { uint8_t valid,type,peer[6]; } g_ble_bonds[4];
static int ble_equal(const uint8_t *a,const uint8_t *b,unsigned n){return !memcmp(a,b,n);}
static uint8_t g_led_level=4,g_stick_center_calibrated,g_hid_cfg_from_ble;
static uint16_t g_stick_center_cal[4];
static uint8_t g_a20_led_refresh;
static volatile uint8_t g_usb_restart_req; static volatile uint16_t g_usb_restart_wait;
static int nvm_save_options(void){return 0;}
static uint8_t a20_tuning_profile(uint8_t p,uint8_t x){(void)p;(void)x;return 0;}
static void a20_unused_stubs(void){(void)g_usb_restart_req;(void)g_usb_restart_wait;(void)nvm_save_options;}
''' + helpers + r'''
static uint8_t g_a20_cal_request,g_stick_calibrating,g_req_led_level,g_a20_reset_centers,g_cal_autosave;
static unsigned g_rumble_wdog, calls, saves, commits, cal_saves; static uint8_t result;
static void hid_cfg_reply(uint8_t op,const uint8_t *data,uint8_t len,uint8_t status)
{ (void)op;(void)data;(void)len;result=status; }
void bt_set_rumble(uint8_t l,uint8_t r){ (void)l;(void)r;calls++;g_rumble_wdog=1; }
static int nvm_save(void){saves++;return 0;}
static int nvm_save_a20_user(void){commits++;return 0;}
static int nvm_save_calibration(void){cal_saves++;return 0;}
static void command(uint8_t op,uint8_t n,uint8_t x,uint8_t y) {
    uint8_t c[64]={0}, r[59]={0}; c[3]=x;c[4]=y; result=0xee; (void)r;
    switch(op) {
''' + cases + r'''
    default: assert(0);
    }
}
int main(void) {
    g_hid_cfg_from_ble=1; g_ble.connected=1;
    command(0x21,0,0,0); assert(result==0); /* unpaired read */
    command(0x22,2,1,10); assert(result==7 && g_a20_tuning[1]==0);
    command(0x24,0,0,0); assert(result==7 && !g_a20_cal_request);
    command(0x25,1,0,0); assert(result==7 && !calls);
    command(0x05,0,0,0); assert(result==0 && saves==1 && !commits);
    g_led_level=3; command(0x05,0,0,0); assert(result==7 && saves==1 && !commits);
    g_led_level=4; g_a20_profile_tuning[0][1]=3; command(0x05,0,0,0); assert(result==7);
    g_a20_profile_tuning[0][1]=0; g_stick_center_calibrated=1;
    command(0x05,0,0,0); assert(result==7); g_stick_center_calibrated=0;
    g_ble.encrypted=1; command(0x22,2,1,10); assert(result==7); /* no bond */
    g_ble_bonds[0].valid=1; g_ble_bonds[0].peer[0]=1;
    command(0x22,2,1,10); assert(result==7); /* wrong peer */
    g_ble.cfg_retained_bond=1; command(0x22,2,1,10); assert(result==7); /* not confirmed */
    g_ble.cfg_retained_bond=2; command(0x22,2,1,10); assert(result==0); /* rotated address */
    g_ble.encrypted=0; command(0x22,2,1,11); assert(result==7);
    g_ble.encrypted=1; g_ble.cfg_retained_bond=0;
    g_ble_bonds[0].peer[0]=0; command(0x22,2,1,10); assert(result==0 && g_a20_tuning[1]==10);
    command(0x05,0,0,0); assert(result==0 && commits==1);
    command(0x24,0,0,0); assert(result==0 && g_a20_cal_request);
    command(0x25,1,1,0); assert(result==0 && calls==1 && g_rumble_wdog==3000);
    g_ble.connected=0; command(0x22,2,1,11); assert(result==7);
    g_hid_cfg_from_ble=0; command(0x22,2,1,11); assert(result==0); /* USB */
    /* Host log: reading is open, clearing takes the paired-BLE gate. */
    { const uint8_t pkt[]={0x10,1,2}; host_log_add(0,0,2,pkt,3); }
    g_hid_cfg_from_ble=1; g_ble.connected=1; g_ble.encrypted=0;
    command(0x2C,1,0,0); assert(result==0 && host_log_total()==1); /* unpaired read */
    command(0x2C,1,0xff,0); assert(result==7 && host_log_total()==1); /* unpaired clear */
    command(0x2C,0,0,0); assert(result==4); /* missing start */
    g_hid_cfg_from_ble=0;
    command(0x2C,1,0xff,0); assert(result==0 && host_log_total()==0); /* USB clear */
    command(0x24,1,5,0); assert(result==0 && g_a20_reset_centers && cal_saves==1 && commits==1); /* reset autosaves, tuning untouched */
    g_a20_reset_centers=0; g_a20_cal_request=0;
    command(0x24,1,0,0); assert(result==0 && g_a20_cal_request && g_cal_autosave); /* center alias [0] */
    command(0x24,0,0,0); assert(result==0); /* repeated center: idempotent */
    g_stick_calibrating=1; command(0x24,0,0,0); assert(result==0); /* while sampling */
    /* Tournament lock: writes and save refused with status 8, reads open. */
    g_options |= STADIA_OPT_TOURNAMENT_LOCK;
    command(0x21,0,0,0); assert(result==0);
    command(0x22,2,1,20); assert(result==8 && g_a20_tuning[1]!=20);
    command(0x24,0,0,0); assert(result==8);
    command(0x05,0,0,0); assert(result==8);
    g_options &= (uint8_t)~STADIA_OPT_TOURNAMENT_LOCK;
    command(0x22,2,1,20); assert(result==0 && g_a20_tuning[1]==20);
    /* Macros: reading a slot is open, writing takes the paired-BLE gate. */
    g_hid_cfg_from_ble=1; g_ble.connected=1; g_ble.encrypted=0;
    command(0x2F,3,0,0); assert(result==0); /* unpaired read */
    command(0x30,4,0,0); assert(result==7); /* unpaired write */
    command(0x2F,3,9,0); assert(result==4); /* bad slot */
    g_hid_cfg_from_ble=0;
    command(0x30,4,0,0); assert(result==0); /* USB chunk staged */
    return 0;
}
'''
with tempfile.TemporaryDirectory() as d:
    c, exe = Path(d) / "access.c", Path(d) / "access"
    c.write_text(test, encoding="utf-8")
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Wno-unused-function", "-Wno-unused-variable", "-I", str(here), str(c), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("A20 BLE access gates passed")

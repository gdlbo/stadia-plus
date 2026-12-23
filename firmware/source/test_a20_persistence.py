"""Exercise the production capture/apply/explicit-save functions with fake NVM."""
from pathlib import Path
import subprocess
import tempfile

here = Path(__file__).resolve().parent
source = (here / "main.c").read_text(encoding="utf-8")
blob = source[source.index("typedef struct {\n    uint32_t magic, version, profile_count;"):source.index("\nstatic nvm_blob_t g_nvm;")]
capture = source[source.index("static void nvm_capture(void)"):source.index("\n/* Signature of everything we persist")]
mirrors = source[source.index("static host_slot_led_t g_host_led;"):source.index("static int host_slot_occupied(void)")]
save = source[source.index("static int nvm_save_a20_user(void)"):source.index("\n#endif", source.index("static int nvm_save_a20_user(void)"))]
test = r'''
#include <stdint.h>
#include <stddef.h>
#include <assert.h>
#include <string.h>
#define STADIA_A20 1
#define STADIA_XBOX_BLE 1
#define PROFILE_COUNT 5
#define PROFILE_SWITCH 0
#define NVM_MAGIC 0x32445453u
#define NVM_VERSION 1u
#define STADIA_OPTIONS_MASK 15u
static uint8_t g_options=1;
typedef struct { uint8_t btn_right,btn_shared,btn_left; uint16_t lx,ly,rx,ry,lt,rt; } pro_input_t;
#include "a20_tuning.h"
#include "macro.h"
#include "host_slots.h"
static macro_slot_t g_macro_slots[MACRO_SLOTS];
typedef struct { uint8_t valid, value; } bt_link_key_t;
typedef struct { uint8_t valid, value; } ble_bond_t;
static uint8_t g_controller_profile, g_xbox_ble, g_led_level=4;
static uint8_t g_profile_link_key_next[PROFILE_COUNT],g_profile_last_peer_valid[PROFILE_COUNT];
static uint8_t g_profile_last_peer_bd[PROFILE_COUNT][6];
static bt_link_key_t g_profile_link_keys[PROFILE_COUNT][4];
static struct { uint8_t next,valid,type,peer[6]; ble_bond_t bonds[4]; } ble_store[2];
static uint8_t g_factory_bt_addr[6],g_factory_bt_addr_valid,g_bt_base_saved;
static uint16_t g_stick_center_cal[4]; static uint8_t g_stick_center_calibrated;
static uint32_t nvm_crc32(const void *data,uint32_t len) {
    const uint8_t *p=data; uint32_t v=2166136261u;
    for(uint32_t i=0;i<len;i++) v=(v^p[i])*16777619u;
    return v;
}
''' + mirrors + blob + r'''
static nvm_blob_t g_nvm, fake_flash;
static uint8_t a20_tuning_profile(uint8_t profile, uint8_t xbox_ble) { (void)xbox_ble; return profile; }
''' + capture + r'''
static int fail_save;
static int nvm_save(void) { nvm_capture(); if(fail_save) return -1; fake_flash=g_nvm; return 0; }
''' + save + r'''
int main(void) {
    /* Legacy record: valid old profile and bond, erased extension. */
    memset(&g_nvm,0xff,sizeof g_nvm);
    g_nvm.profile=2; g_nvm.xbox_ble=0; g_nvm.keys[0][0].valid=1;
    g_nvm.keys[0][0].value=77; g_nvm.ble[0].bonds[0].value=42;
    nvm_apply();
    assert(g_controller_profile==2 && g_profile_link_keys[0][0].value==77);
    assert(ble_store[0].bonds[0].value==42 && g_a20_committed.tuning[0]==4);
    assert(!g_a20_committed.centers_valid);
    uint16_t adc[6]={101,102,103,104,5,6};
    a20_restore_centers(adc,g_stick_center_cal,g_stick_center_calibrated);
    assert(g_stick_center_cal[2]==103);
    g_led_level=1; g_a20_tuning[1]=20;
    for(unsigned i=0;i<4;i++) g_stick_center_cal[i]=(uint16_t)(2000+i);
    g_stick_center_calibrated=1;
    assert(nvm_save()==0); /* automatic save: committed defaults only */
    assert(fake_flash.tuning[0]==4 && fake_flash.tuning[1]==0 && !fake_flash.centers.valid);
    assert(fake_flash.keys[0][0].value==77 && fake_flash.ble[0].bonds[0].value==42);
    assert(nvm_save_a20_user()==0);
    assert(fake_flash.tuning[0]==1 && fake_flash.tuning[1]==20);
    assert(fake_flash.centers.valid && fake_flash.centers.centers[2]==2002);
    g_led_level=3; g_a20_tuning[1]=30; g_stick_center_cal[2]=1234;
    fail_save=1; assert(nvm_save_a20_user()!=0); fail_save=0;
    assert(nvm_save()==0); /* failed SAVE must not promote pending values */
    assert(fake_flash.tuning[0]==1 && fake_flash.tuning[1]==20 && fake_flash.centers.centers[2]==2002);
    memset(g_stick_center_cal,0,sizeof g_stick_center_cal); g_stick_center_calibrated=0;
    a20_reset(); g_nvm=fake_flash; nvm_apply();
    assert(g_led_level==1 && g_a20_tuning[1]==20 && g_stick_center_calibrated);
    uint16_t startup[6]={1,2,3,4,5,6};
    a20_restore_centers(startup,g_stick_center_cal,g_stick_center_calibrated);
    assert(startup[0]==2000 && startup[2]==2002 && startup[4]==5);
    startup[2]=9; a20_restore_centers(startup,g_stick_center_cal,g_stick_center_calibrated);
    assert(startup[2]==2002); /* STOP wake follows the same restoration path. */
    g_nvm.centers.crc^=1; g_stick_center_calibrated=0; nvm_apply();
    assert(!g_stick_center_calibrated); /* corrupt center section ignored */
    g_nvm.centers.crc^=1;

    /* Extension keys, range calibration and options round-trip. */
    g_a20_tuning[A20_K_R_DEADZONE]=17; g_a20_tuning[A20_K_TURBO]=5;
    g_stick_range=(a20_range_t){.neg={900,900,900,900},.pos={1000,1000,1000,1000},.valid=1};
    g_options=3;
    assert(nvm_save_a20_user()==0);
    assert(fake_flash.profile_ext[2][0]==17 && fake_flash.profile_ext[2][7]==5);
    assert(fake_flash.range.valid==1 && fake_flash.options==3);
    a20_reset(); g_stick_range=(a20_range_t){0}; g_stick_range_committed=(a20_range_t){0}; g_options=1;
    g_nvm=fake_flash; nvm_apply();
    assert(g_a20_tuning[A20_K_R_DEADZONE]==17 && g_a20_tuning[A20_K_TURBO]==5);
    assert(g_stick_range.valid && g_stick_range.pos[3]==1000 && g_options==3);
    /* A blob written before the extension: erased tail, right stick inherits. */
    g_nvm=fake_flash; memset(&g_nvm.profile_ext_magic,0xff,sizeof(g_nvm)-offsetof(nvm_blob_t,profile_ext_magic));
    g_nvm.profile_tuning[2][1]=12; g_nvm.profile_tuning_crc=nvm_crc32(g_nvm.profile_tuning,sizeof(g_nvm.profile_tuning));
    g_options=1; nvm_apply();
    assert(g_a20_tuning[1]==12 && g_a20_tuning[A20_K_R_DEADZONE]==12 && g_a20_tuning[A20_K_TURBO]==0);
    assert(g_options==1);

    /* Schema v2 round-trip, including the tournament lock option. */
    g_nvm=fake_flash; nvm_apply();
    g_a20_tuning[A20_K_R_OUTER]=21; g_a20_tuning[A20_K_L_EXPONENT]=24;
    g_a20_tuning[A20_K_SOCD]=2; g_a20_tuning[A20_K_LED_PATTERN]=3;
    g_a20_tuning[A20_K_TRIG_HAIR]=3; g_options=1|4;
    assert(nvm_save_a20_user()==0);
    assert(fake_flash.profile_v2_version==1 && fake_flash.profile_v2_size==A20_V2_SIZE);
    assert(fake_flash.profile_v2[2][A20_K_SOCD-A20_V1_SIZE]==2);
    a20_reset(); g_options=1; g_nvm=fake_flash; nvm_apply();
    assert(g_a20_tuning[A20_K_R_OUTER]==21 && g_a20_tuning[A20_K_L_EXPONENT]==24);
    assert(g_a20_tuning[A20_K_SOCD]==2 && g_a20_tuning[A20_K_LED_PATTERN]==3);
    assert(g_a20_tuning[A20_K_TRIG_HAIR]==3 && g_options==(1|4));
    /* A blob from before schema v2: erased v2 tail migrates to defaults
     * derived from the shared values, the rest of the record survives. */
    g_nvm=fake_flash;
    memset(&g_nvm.profile_v2_magic,0xff,sizeof(g_nvm)-offsetof(nvm_blob_t,profile_v2_magic));
    g_nvm.profile_ext[2][2]=14; /* shared outer deadzone */
    g_nvm.profile_ext_crc=nvm_crc32(g_nvm.profile_ext,sizeof(g_nvm.profile_ext));
    a20_reset(); nvm_apply();
    assert(g_a20_tuning[A20_K_OUTER]==14 && g_a20_tuning[A20_K_R_OUTER]==14);
    assert(g_a20_tuning[A20_K_L_EXPONENT]==16 && g_a20_tuning[A20_K_SOCD]==0);
    /* A corrupt v2 record falls back the same way, not to garbage. */
    g_nvm=fake_flash; g_nvm.profile_v2_crc^=1; a20_reset(); nvm_apply();
    assert(g_a20_tuning[A20_K_SOCD]==0 && g_a20_tuning[A20_K_R_DEADZONE]==17);

    assert(g_macro_slots[0].step_count==0); /* pre-macro blob: empty slots */

    /* Macro slots round-trip; one corrupt slot leaves the others. */
    for(unsigned i=0;i<MACRO_SLOTS;i++) macro_slot_clear(&g_macro_slots[i]);
    g_macro_slots[1].flags=MACRO_FLAG_ENABLED;
    macro_store_mask24(g_macro_slots[1].trigger,1u<<15);
    g_macro_slots[1].step_count=1;
    macro_store_mask24(g_macro_slots[1].steps[0],1u);
    g_macro_slots[1].steps[0][9]=10;
    macro_slot_seal(&g_macro_slots[1]);
    g_macro_slots[2]=g_macro_slots[1];
    assert(nvm_save()==0);
    assert(fake_flash.macro_magic==0x3143414du && fake_flash.macros[1].step_count==1);
    for(unsigned i=0;i<MACRO_SLOTS;i++) macro_slot_clear(&g_macro_slots[i]);
    g_nvm=fake_flash; g_nvm.macros[2].steps[0][3]^=1; /* break slot 2 CRC */
    nvm_apply();
    assert(g_macro_slots[1].step_count==1 && g_macro_slots[1].flags==MACRO_FLAG_ENABLED);
    assert(g_macro_slots[2].step_count==0);

    /* Joint tails: v2 tuning, macro slots and both new option bits
     * (tournament lock + audio rumble) survive together. */
    g_nvm=fake_flash; nvm_apply();
    g_a20_tuning[A20_K_SOCD]=2; g_options=1|4|8;
    assert(nvm_save_a20_user()==0);
    assert(fake_flash.profile_v2_magic==0x33505441u && fake_flash.macro_magic==0x3143414du);
    assert(fake_flash.options==(1|4|8) && fake_flash.macros[1].step_count==1);
    a20_reset(); g_options=1;
    for(unsigned i=0;i<MACRO_SLOTS;i++) macro_slot_clear(&g_macro_slots[i]);
    g_nvm=fake_flash; nvm_apply();
    assert(g_a20_tuning[A20_K_SOCD]==2 && g_options==(1|4|8));
    assert(g_macro_slots[1].step_count==1 && g_macro_slots[1].flags==MACRO_FLAG_ENABLED);
    /* Legacy macro-only blob: MAC1 at the v2 offset moves after the v2
     * record, v2 tuning migrates to defaults, macros survive. */
    g_nvm=fake_flash;
    memset(&g_nvm.profile_v2_magic,0xff,sizeof(g_nvm)-offsetof(nvm_blob_t,profile_v2_magic));
    memcpy(&g_nvm.profile_v2_magic,"MAC1",4);
    ((uint8_t *)&g_nvm.profile_v2_magic)[4]=1;
    memcpy((uint8_t *)&g_nvm.profile_v2_magic+8,&g_macro_slots[1],sizeof(macro_slot_t));
    for(unsigned i=0;i<MACRO_SLOTS;i++) macro_slot_clear(&g_macro_slots[i]);
    a20_reset(); nvm_apply();
    assert(g_a20_tuning[A20_K_SOCD]==0);
    assert(g_macro_slots[0].step_count==1 && g_macro_slots[0].flags==MACRO_FLAG_ENABLED);
    assert(nvm_save()==0);
    assert(fake_flash.profile_v2_magic==0x33505441u && fake_flash.macro_magic==0x3143414du);
    assert(fake_flash.macros[0].step_count==1 && fake_flash.macros[1].step_count==0);
    /* Host slots round-trip; a dedicated slot's last peer is persisted
     * in the HOST1 record, never as the legacy last peer. */
    g_controller_profile=0; g_xbox_ble=1;
    g_profile_last_peer_valid[0]=1; g_profile_last_peer_bd[0][0]=0x11;
    ble_store[1].valid=1; ble_store[1].peer[0]=0x22;
    host_mirrors_load();
    host_mirrors_stash();
    g_host_slot_classic[0]=2; g_host_slot_ble[1]=1;
    g_host_dedicated_classic[0]=(uint8_t)(1u<<2);
    g_host_dedicated_ble[1]=(uint8_t)(1u<<1);
    host_mirrors_load();
    assert(!g_profile_last_peer_valid[0]); /* slot 3 mirror starts empty */
    g_profile_last_peer_valid[0]=1; g_profile_last_peer_bd[0][0]=0x33;
    ble_store[1].valid=1; ble_store[1].peer[0]=0x44;
    assert(nvm_save()==0);
    assert(fake_flash.last_valid[0] && fake_flash.last_peer[0][0]==0x11);
    assert(fake_flash.ble[1].valid && fake_flash.ble[1].peer[0]==0x22);
    assert(fake_flash.host_slots.classic_sel[0]==2 && fake_flash.host_slots.ble_sel[1]==1);
    assert(fake_flash.host_slots.last_classic[0][1][0]==0x33);
    assert(fake_flash.host_slots.last_ble[1][0][0]==0x44);
    g_nvm=fake_flash; nvm_apply();
    assert(g_host_slot_classic[0]==2 && g_host_slot_ble[1]==1);
    assert(g_profile_last_peer_valid[0] && g_profile_last_peer_bd[0][0]==0x33);
    assert(ble_store[1].valid && ble_store[1].peer[0]==0x44);
    assert(g_profile_link_keys[0][0].value==77); /* bonds untouched */

    /* Pre-host-slots blob (erased tail): slot 1 defaults, bonds intact. */
    g_nvm=fake_flash;
    memset(&g_nvm.host_slots,0xff,sizeof(g_nvm.host_slots));
    nvm_apply();
    assert(g_host_slot_classic[0]==0 && g_host_slot_ble[1]==0);
    assert(g_profile_last_peer_bd[0][0]==0x11);
    assert(g_profile_link_keys[0][0].value==77 && ble_store[0].bonds[0].value==42);

    /* Corrupt HOST1 record: same defaults, bonds intact. */
    g_nvm=fake_flash; g_nvm.host_slots.classic_sel[0]^=1;
    nvm_apply();
    assert(g_host_slot_classic[0]==0 && g_host_slot_ble[1]==0);
    assert(g_profile_link_keys[0][0].value==77);
    return 0;
}
'''
with tempfile.TemporaryDirectory() as d:
    c, exe = Path(d) / "nvm.c", Path(d) / "nvm"
    c.write_text(test, encoding="utf-8")
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Wno-unused-function", "-Wno-unused-variable", "-I", str(here), str(c), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("A20 persistence and center restoration passed")

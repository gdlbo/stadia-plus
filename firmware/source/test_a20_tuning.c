#include <assert.h>
#include <stdint.h>
#include <string.h>
enum { PROFILE_SWITCH=0, PROFILE_STADIA=2, PROFILE_COUNT=5 };
typedef struct { uint8_t btn_right,btn_shared,btn_left; uint16_t lx,ly,rx,ry,lt,rt; } pro_input_t;
#include "a20_tuning.h"

int main(void) {
    const uint8_t defaults[25]={4,0,0,0,100,100,3,10,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16};
    assert(!memcmp(g_a20_tuning,defaults,25));
    assert(a20_valid(defaults));
    uint8_t erased[25]; memset(erased,0xff,sizeof erased);
    assert(!a20_valid(erased)); /* An erased legacy extension cannot be applied. */
    assert(!a20_load(0xffffffffu,erased,0xffffffffu,0u));
    assert(!memcmp(g_a20_tuning,defaults,25));
    uint8_t saved[25]; memcpy(saved,defaults,25); saved[0]=1;
    assert(!a20_load(0x30325441u,saved,1u,2u));
    assert(a20_load(0x30325441u,saved,1u,1u)); assert(g_a20_tuning[0]==1);
    assert(a20_load(0x30325441u,defaults,1u,1u));
    assert(!a20_set(1,41)); assert(!a20_set(4,0));
    assert(a20_set(3,75)); assert(!a20_set(4,75)); assert(a20_set(4,80));
    assert(a20_trigger(0)==0 && a20_trigger(1023)==1023);
    assert(a20_set(3,0)); assert(a20_set(4,100));
    assert(a20_axis(0)==0 && a20_axis(2048)==2048 && a20_axis(4095)==4095);
    assert(a20_set(1,40)); assert(a20_axis(2049)==2048 && a20_axis(4095)==4095);
    assert(a20_set(2,1)); assert(a20_axis(4095)==4095);
    assert(a20_set(2,2)); assert(a20_axis(0)==0);
    pro_input_t p={.btn_right=8,.btn_shared=2,.btn_left=64};
    a20_remap(&p,PROFILE_STADIA); assert(p.btn_right==8 && p.btn_shared==2 && p.btn_left==64);
    p=(pro_input_t){.btn_right=4}; a20_remap(&p,PROFILE_SWITCH); assert(p.btn_right==4);
    assert(a20_set(8,1)); p=(pro_input_t){.btn_right=12}; a20_remap(&p,PROFILE_STADIA);
    assert(p.btn_right==4); /* Both A and B may target B. */
    assert(!a20_set(8,17));
    a20_reset(); assert(!memcmp(g_a20_tuning,defaults,25));
    a20_reset_profiles();
    a20_profile_select(1);
    assert(a20_set(1,12));
    a20_profile_store_live(1);
    a20_profile_select(0); assert(g_a20_tuning[1]==0);
    a20_profile_select(1); assert(g_a20_tuning[1]==12);
    a20_reset_profiles();
    a20_profile_select(1); assert(!memcmp(g_a20_tuning,defaults,25));
    return 0;
}

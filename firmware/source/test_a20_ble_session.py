"""Host-test retained-bond session metadata and A20 authorization."""
from pathlib import Path
import re
import subprocess
import tempfile

here = Path(__file__).resolve().parent
ble = (here / "ble_hogp.h").read_text(encoding="utf-8")
main = (here / "main.c").read_text(encoding="utf-8")


def find(pattern, text, start=0):
    """Whitespace-insensitive anchor lookup (survives clang-format)."""
    match = re.search(pattern, text[start:])
    assert match, pattern
    return start + match.start()


bond = ble[find(r"typedef\s+struct\s*\{\s*uint8_t\s+valid\s*,\s*type\s*,\s*peer\[6\]", ble):ble.index("\n#if STADIA_XBOX_BLE")]
session = ble[find(r"typedef\s+struct\s*\{\s*uint8_t\s+connected\s*,\s*encrypted", ble):ble.index("\n/* Set from the BLE/ATT path")]
reset_start = ble.index("static void ble_link_reset(")
reset = ble[reset_start:ble.index("static void ble_pair_fail(", reset_start)]
flow = ble[ble.index("static void ble_ltk_request("):ble.index("static void ble_clear_peer(")]
access = main[main.index("static int a20_cfg_ble_paired(void)"):main.index("\nstatic int a20_has_pending_changes(void)")]
sc = (here / "ble_sc.h").read_text(encoding="utf-8")
assert re.search(r"g_ble\.cfg_retained_bond\s*=\s*2u\s*;", sc), "SC pairing must authorize the encrypted A20 session"
test = r'''
#include <stdint.h>
#include <assert.h>
#include <string.h>
#define STADIA_A20 1
#define STADIA_BLE_SC 1
#define STADIA_BLE_PROFILE 1
#define STADIA_XBOX_BLE 0
enum { BLE_SMP_IDLE, BLE_SMP_ENCRYPT, BLE_SMP_KEY_REPLY, BLE_SMP_BONDED };
enum { SC_WAIT_ENCRYPT=1 };
''' + bond + "\n" + session + r'''
#include "host_slots.h"
static uint8_t g_xbox_ble, test_host_slot;
static uint8_t host_current_slot(void){return test_host_slot;}
static ble_bond_t g_ble_bonds[4];
static uint8_t g_ble_bond_next,g_ble_last_valid,g_ble_last_type,g_ble_last_peer[6],g_ble_bond_dirty;
static struct { int negotiated,stage; } g_sc;
static void ble_copy(uint8_t *d,const uint8_t *s,unsigned n){memcpy(d,s,n);}
static int ble_equal(const uint8_t *a,const uint8_t *b,unsigned n){return !memcmp(a,b,n);}
static void ble_put16(uint8_t *p,uint16_t n){p[0]=(uint8_t)n;p[1]=(uint8_t)(n>>8);}
static uint16_t ble_u16(const uint8_t *p){return (uint16_t)(p[0]|((uint16_t)p[1]<<8));}
static void ble_sc_abort(void){}
static void profile_bt_rumble_reset(void){}
static void ble_sc_bond(void){}
static void sc_wipe(void *p,unsigned n){memset(p,0,n);}
static void ble_command(uint16_t op,const uint8_t *p,unsigned n){(void)op;(void)p;(void)n;}
static void ble_send(unsigned ch,const uint8_t *p,unsigned n){(void)ch;(void)p;(void)n;}
''' + reset + "\n" + flow + "\n" + access + r'''
int main(void) {
    uint8_t own[6]={0}, nonce[8]={0};
    g_ble_bonds[0].valid=1;g_ble_bonds[0].sc=1;g_ble_bonds[0].peer[0]=9;
    ble_link_reset(own);g_ble.connected=1;g_ble.peer[0]=1;
    ble_ltk_request(nonce,0);assert(g_ble.cfg_retained_bond==1);
    assert(!a20_cfg_ble_paired());
    g_ble.encrypted=1;g_ble.peer[0]=9;assert(!a20_cfg_ble_paired());
    g_ble.encrypted=0;g_ble.peer[0]=1;
    ble_encryption(1);assert(g_ble.cfg_retained_bond==2 && a20_cfg_ble_paired());
    g_ble.connected=0;assert(!a20_cfg_ble_paired()); /* disconnect is never trusted */
    ble_link_reset(own);assert(!g_ble.cfg_retained_bond && !g_ble.connected);
    g_ble.connected=1;g_ble.peer[0]=2;
    ble_ltk_request(nonce,0);assert(g_ble.cfg_retained_bond==1);
    ble_encryption(0);assert(!g_ble.cfg_retained_bond && !a20_cfg_ble_paired());
    ble_encryption(1);assert(!a20_cfg_ble_paired()); /* failure cannot be revived */
    ble_ltk_request(nonce,0);ble_encryption(1);assert(a20_cfg_ble_paired());
    ble_encryption(0);assert(!g_ble.cfg_retained_bond && !a20_cfg_ble_paired());
    ble_link_reset(own);g_ble.connected=1;g_ble.encrypted=1;g_ble.peer[0]=9;
    assert(a20_cfg_ble_paired()); /* exact-address newly saved bond remains accepted */
    /* Dedicated slot 3: the slot-1 SC bond must not answer LTK requests
     * or authorize config; only entry 2 is visible. */
    test_host_slot=2; g_host_dedicated_ble[0]=(uint8_t)(1u<<2);
    ble_link_reset(own);g_ble.connected=1;g_ble.peer[0]=1;
    ble_ltk_request(nonce,0);assert(!g_ble.cfg_retained_bond);
    g_ble_bonds[2].valid=1;g_ble_bonds[2].sc=1;g_ble_bonds[2].peer[0]=7;
    ble_ltk_request(nonce,0);assert(g_ble.cfg_retained_bond==1);
    ble_encryption(1);assert(a20_cfg_ble_paired());
    /* Back in slot 1, the dedicated entry is invisible there too. */
    test_host_slot=0;g_ble_bonds[0].valid=0;
    ble_link_reset(own);g_ble.connected=1;g_ble.peer[0]=7;g_ble.encrypted=1;
    assert(!a20_cfg_ble_paired());
    ble_ltk_request(nonce,0);assert(!g_ble.cfg_retained_bond);
    return 0;
}
'''
with tempfile.TemporaryDirectory() as d:
    c, exe = Path(d) / "session.c", Path(d) / "session"
    c.write_text(test, encoding="utf-8")
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Wno-unused-function", "-Wno-unused-variable", "-I", str(here), str(c), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("A20 retained-bond lifecycle passed")

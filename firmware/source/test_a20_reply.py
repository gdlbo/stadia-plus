"""Compile the actual reply routine with host stubs to check frame correlation."""
from pathlib import Path
import subprocess
import tempfile

source = Path(__file__).with_name("main.c").read_text(encoding="utf-8")
start = source.index("static void hid_cfg_reply(")
end = source.index("\nstatic void hid_cfg_poll(", start)
routine = source[start:end]
test = r'''
#include <stdint.h>
#include <assert.h>
#define STADIA_A20 1
#define HID_CFG_MAGIC 0x5a
static uint8_t g_a20_transaction, g_hid_cfg_from_ble;
static volatile uint8_t g_hid_cfg_state[64];
static void ble_cfg_notify(const uint8_t *p, unsigned n) { (void)p; (void)n; }
''' + routine + r'''
static void check_xor(void) {
    uint8_t x=0; for (unsigned i=0;i<63;i++) x^=g_hid_cfg_state[i];
    assert(x==g_hid_cfg_state[63]);
}
int main(void) {
    const uint8_t data[]={4,7}; g_a20_transaction=0x93;
    hid_cfg_reply(0x22,data,2,0); check_xor();
    assert(g_hid_cfg_state[1]==0xa2 && g_hid_cfg_state[2]==2);
    assert(g_hid_cfg_state[3]==4 && g_hid_cfg_state[4]==7 && g_hid_cfg_state[62]==0x93);
    hid_cfg_reply(0x25,0,0,4); check_xor();
    assert(g_hid_cfg_state[1]==0xff && g_hid_cfg_state[3]==4);
    assert(g_hid_cfg_state[4]==0x25 && g_hid_cfg_state[62]==0x93);
    hid_cfg_reply(0x05,0,0,0); check_xor();
    assert(g_hid_cfg_state[1]==0x85 && g_hid_cfg_state[62]==0x93);
    hid_cfg_reply(0x05,0,0,7); check_xor();
    assert(g_hid_cfg_state[1]==0xff && g_hid_cfg_state[3]==7 && g_hid_cfg_state[62]==0x93);
    g_a20_transaction=0; hid_cfg_reply(0x05,0,0,0); check_xor();
    assert(g_hid_cfg_state[62]==0);
    hid_cfg_reply(0x01,data,2,0); check_xor(); assert(g_hid_cfg_state[62]==0);
    return 0;
}
'''
with tempfile.TemporaryDirectory() as d:
    c = Path(d) / "reply.c"
    exe = Path(d) / "reply"
    c.write_text(test, encoding="utf-8")
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(c), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("A20 reply correlation passed")

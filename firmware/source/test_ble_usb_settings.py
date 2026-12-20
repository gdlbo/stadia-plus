"""Host-test the Xbox BLE settings exception while USB owns game input."""
from pathlib import Path
import subprocess
import tempfile

here = Path(__file__).resolve().parent
policy = (here / "ble_reconnect_policy.h").read_text(encoding="utf-8")
start = policy.index("static int ble_usb_settings_allowed(")
end = policy.index("\n}", start) + 2
test = r'''
#include <assert.h>
''' + policy[start:end] + r'''
int main(void) {
    assert(ble_usb_settings_allowed(0, 0));
    assert(ble_usb_settings_allowed(0, 1));
    assert(!ble_usb_settings_allowed(1, 0));
    assert(ble_usb_settings_allowed(1, 1));
    return 0;
}
'''
with tempfile.TemporaryDirectory() as directory:
    source = Path(directory) / "usb_settings.c"
    executable = Path(directory) / "usb_settings"
    source.write_text(test, encoding="utf-8")
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", str(source), "-o", str(executable)], check=True)
    subprocess.run([str(executable)], check=True)
print("Xbox BLE USB settings policy passed")

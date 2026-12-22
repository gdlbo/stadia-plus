#pragma once
#include <stdint.h>

/* Explicit resume is allowed only with a retained BLE peer/bond. Peripheral
 * reconnect means connectable advertising; central initiates the LE link. */
static int ble_start_reconnect_eligible(int radio, int connected, int paging, int remembered,
                                        int sleeping) {
    return radio && !connected && !paging && remembered && !sleeping;
}
/* Suppress advertising after intentional triple-click disconnect and throughout
 * shutdown, including callbacks from async public-key completion/disconnection.
 * This gate applies to ALL peers; last-peer RAM bonds are not erased. */
static int ble_advertising_allowed(int sleeping, int user_blocked, int until_explicit_resume) {
    return !sleeping && !(user_blocked && until_explicit_resume);
}
/* Xbox BLE identity uses USB XUSB for game input while retaining BLE GATT for
 * settings. A wired host mutes BLE game reports, not the settings endpoint. */
static int ble_usb_settings_allowed(int wired_input, int xbox_ble) {
    return !wired_input || xbox_ble;
}

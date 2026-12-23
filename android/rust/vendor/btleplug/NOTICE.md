# Vendored btleplug

This is a vendored copy of [btleplug](https://github.com/deviceplug/btleplug) 0.13.7, trimmed to the library code and `LICENSE.md`. It is not taken from crates.io because of two local changes upstream does not have:

- `add_peripheral_by_address` — connecting to an already bonded controller by its Bluetooth address. Upstream cannot do this: `PeripheralId` is not constructible outside the crate, so `Central::add_peripheral` cannot be called from an address. A bonded Stadia controller busy as a system gamepad does not advertise, so scanning never finds it.
- The Android Java layer (`src/droidplug/java`) is not vendored. The app ships its own Kotlin port of those classes instead.

If upstream gains a way to construct a `PeripheralId` from an address, this copy can go away and the crate can be used directly.

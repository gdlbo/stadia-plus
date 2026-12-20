# stadiatool

`stadiatool.py` communicates with a Stadia Controller bootloader over USB and provides commands for device information, flashloader startup, firmware flashing, flash dumps, and reset. The project uses the files in its `data/` directory when starting the flashloader.

## Install

Use Python 3 and install the dependency from this directory:

```sh
python3 -m pip install -r requirements.txt
```

## Commands

Run commands from this directory. Depending on the host, you may need USB device access permissions.

```sh
python3 stadiatool.py info
python3 stadiatool.py flashloader [restricted_ivt_flashloader.bin]
python3 stadiatool.py flash_firmware <firmware_signed.bin>
python3 stadiatool.py dump <start> <end> <dump.bin>
python3 stadiatool.py reset [slot]
```

`info` reads available device information. `flashloader` starts the flashloader while the controller is in NXP SDP mode. `flash_firmware` writes a compatible signed image while in flashloader mode. `dump` reads a flash address range, and `reset` restarts the device.

Only flash images built for the correct controller and bootloader layout. The source license is provided in `LICENSE.txt`.

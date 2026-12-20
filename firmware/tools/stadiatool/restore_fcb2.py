import sys
import usb.core
import flashloader

FCB = r'/mnt/c/Users/Kr3st1k/Videos/fdefd/low_256k_readonly.bin'


def open_fl():
    dev = usb.core.find(idVendor=0x15a2, idProduct=0x0073)
    if dev is None:
        return None
    try:
        for cfg in dev:
            for intf in cfg:
                try:
                    if dev.is_kernel_driver_active(intf.bInterfaceNumber):
                        dev.detach_kernel_driver(intf.bInterfaceNumber)
                except Exception:
                    pass
    except Exception:
        pass
    return flashloader.Flashloader(dev)


def main():
    fl = open_fl()
    if fl is None:
        print('no flashloader')
        return 1
    fl.set32(0x2000, 0xC0000206)
    fl.configure_memory(9, 0x2000)
    data = open(FCB, 'rb').read()[:0x1000]
    print('fcb head', data[:16].hex())
    print('erase...')
    fl.flash_erase_region(0x60000000, 0x1000)
    print('program...')
    fl.write_memory(0x60000000, data)
    print('done, reset')
    fl.reset()
    return 0


if __name__ == '__main__':
    raise SystemExit(main())

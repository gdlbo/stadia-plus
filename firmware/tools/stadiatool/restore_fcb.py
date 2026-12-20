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


def setup(fl):
    fl.set32(0x2000, 0xC0000206)     # Giga-16m config for the flashloader
    fl.configure_memory(9, 0x2000)


def main():
    fl = open_fl()
    if fl is None:
        print('no flashloader (15a2:0073)')
        return 1
    setup(fl)
    data = open(FCB, 'rb').read()[:0x1000]
    print('fcb bytes', len(data), 'head', data[:16].hex())
    before = fl.read_memory(0x60000000, 16)
    print('before', before.hex())
    fl.flash_erase_region(0x60000000, 0x1000)
    fl.write_memory(0x60000000, data)
    after = fl.read_memory(0x60000000, 16)
    print('after ', after.hex())
    ok = after == data[:16]
    print('MATCH' if ok else 'MISMATCH')
    if ok:
        fl.reset()
        print('reset sent')
    return 0 if ok else 2


if __name__ == '__main__':
    raise SystemExit(main())

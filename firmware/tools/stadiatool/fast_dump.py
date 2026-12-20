import sys
import time
import usb.core
import usb.util
import flashloader


def _detach(dev):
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


def open_flashloader(tries=40):
    last = None
    for _ in range(tries):
        dev = None
        try:
            dev = usb.core.find(idVendor=0x15a2, idProduct=0x0073)
        except Exception as e:
            last = e
        if dev is not None:
            _detach(dev)
            try:
                return flashloader.Flashloader(dev)
            except Exception as e:
                last = e
                try:
                    usb.util.dispose_resources(dev)
                except Exception:
                    pass
        time.sleep(1.0)
    raise last if last else RuntimeError("no flashloader")


def main():
    start = int(sys.argv[1], 0)
    end = int(sys.argv[2], 0)
    out = sys.argv[3]
    fl = open_flashloader()
    blk = 512
    a = start
    n = 0
    with open(out, "wb") as f:
        while a < end:
            sz = min(blk, end - a)
            d = fl.read_memory(a, sz)
            if len(d) != sz:
                d = fl.read_memory(a, sz)
            if len(d) != sz:
                print(f"\nshort read at 0x{a:08x}: got {len(d)} want {sz}", flush=True)
                return 2
            f.write(d)
            a += sz
            n += 1
            if n % 64 == 0:
                print(f"\r{n*blk}/{end-start}", end="", flush=True)
    print(f"\ndone {end-start} bytes", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

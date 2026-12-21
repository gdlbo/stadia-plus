package dev.stadia.hidconfig;

import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.hardware.usb.UsbConstants;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbInterface;
import android.hardware.usb.UsbManager;
import android.os.Build;

import java.util.Arrays;

/**
 * USB Host transport for the vendor configuration HID interface (report 0x10).
 * Android does not parse HID report descriptors, so open() probes every HID
 * interface with GET_REPORT and keeps the one that answers with magic 0x5A.
 */
public final class UsbHid {
    private static final int REPORT_ID = 0x10;
    private static final int MAGIC = 0x5A;
    private static final String ACTION_USB_PERMISSION = "dev.stadia.hidconfig.USB_PERMISSION";

    private static Context ctx;
    private static UsbManager usb;
    private static UsbDeviceConnection conn;
    private static UsbInterface iface;

    private UsbHid() {}

    public static synchronized void init(Context c) {
        ctx = c.getApplicationContext();
        usb = (UsbManager) ctx.getSystemService(Context.USB_SERVICE);
    }

    public static synchronized boolean isOpen() {
        return conn != null && iface != null;
    }

    private static boolean known(UsbDevice d) {
        int vid = d.getVendorId();
        int pid = d.getProductId();
        if (vid == 0x18D1) return pid == 0x9400;
        if (vid == 0x057E) return pid == 0x2009;
        if (vid == 0x054C) return pid == 0x0CE6 || pid == 0x05C4;
        if (vid == 0x045E) return pid == 0x028E || pid == 0x5D10 || pid == 0x0B13 || pid == 0x0B20;
        return false;
    }

    private static UsbDevice candidate() {
        if (usb == null) return null;
        for (UsbDevice d : usb.getDeviceList().values()) {
            if (!known(d)) continue;
            for (int i = 0; i < d.getInterfaceCount(); i++) {
                if (d.getInterface(i).getInterfaceClass() == UsbConstants.USB_CLASS_HID) {
                    return d;
                }
            }
        }
        return null;
    }

    /** The system must add EXTRA_DEVICE, so the intent is mutable on Android 12+ but explicit (Android 14). */
    private static void requestPermission(UsbDevice d) {
        int flags = Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0;
        Intent intent = new Intent(ACTION_USB_PERMISSION).setPackage(ctx.getPackageName());
        PendingIntent pi = PendingIntent.getBroadcast(ctx, 0, intent, flags);
        usb.requestPermission(d, pi);
    }

    /** Never throws: every failure is reported as a message the UI can translate. */
    public static synchronized String open() {
        try {
            return openInternal();
        } catch (Throwable t) {
            close();
            return "USB access failed";
        }
    }

    private static String openInternal() {
        close();
        if (ctx == null) return "USB host not initialized";
        if (usb == null || !ctx.getPackageManager().hasSystemFeature(
                android.content.pm.PackageManager.FEATURE_USB_HOST)) {
            return "USB host mode is not supported on this device";
        }
        UsbDevice d = candidate();
        if (d == null) return "Stadia controller not found on USB";
        if (!usb.hasPermission(d)) {
            requestPermission(d);
            return "USB permission requested. Tap USB again after allowing it";
        }
        for (int i = 0; i < d.getInterfaceCount(); i++) {
            UsbInterface itf = d.getInterface(i);
            if (itf.getInterfaceClass() != UsbConstants.USB_CLASS_HID) continue;
            UsbDeviceConnection c = usb.openDevice(d);
            if (c == null) continue;
            if (!c.claimInterface(itf, true)) {
                c.close();
                continue;
            }
            byte[] probe = new byte[REPORT_ID == 0 ? 64 : 65];
            byte[] info = new byte[64];
            info[0] = MAGIC;
            info[1] = 0x01; // GET_INFO
            for (int k = 0; k < 63; k++) info[63] ^= info[k];
            probe[0] = (byte) REPORT_ID;
            System.arraycopy(info, 0, probe, 1, 64);
            c.controlTransfer(0x21, 0x09, (3 << 8) | REPORT_ID, itf.getId(),
                    probe, probe.length, 500);
            try { Thread.sleep(8); } catch (InterruptedException ignored) {}
            int n = c.controlTransfer(0xA1, 0x01, (3 << 8) | REPORT_ID, itf.getId(),
                    probe, probe.length, 500);
            if (n >= 64
                    && (probe[0] & 0xFF) == REPORT_ID
                    && (probe[1] & 0xFF) == MAGIC
                    && (probe[2] & 0xFF) == 0x81
                    && (probe[4] & 0xFF) == 0x01) {
                conn = c;
                iface = itf;
                return "OK";
            }
            c.releaseInterface(itf);
            c.close();
        }
        return "configuration HID interface not found";
    }

    public static synchronized void close() {
        if (conn != null) {
            if (iface != null) {
                try { conn.releaseInterface(iface); } catch (Throwable ignored) {}
            }
            try { conn.close(); } catch (Throwable ignored) {}
        }
        conn = null;
        iface = null;
    }

    /** Returns null (never throws) when the transfer fails, e.g. after unplugging. */
    public static synchronized byte[] command(byte[] frame) {
        try {
            return commandInternal(frame);
        } catch (Throwable t) {
            return null;
        }
    }

    private static byte[] commandInternal(byte[] frame) {
        if (conn == null || iface == null) throw new IllegalStateException("USB not open");
        int reqOp = frame.length > 1 ? (frame[1] & 0xFF) : 0;
        byte[] data = new byte[65];
        data[0] = (byte) REPORT_ID;
        System.arraycopy(frame, 0, data, 1, Math.min(64, frame.length));
        byte[] reply = new byte[65];
        for (int attempt = 0; attempt < 3; attempt++) {
            int n = conn.controlTransfer(0x21, 0x09, (3 << 8) | REPORT_ID, iface.getId(),
                    data, data.length, 1000);
            if (n < 0) throw new IllegalStateException("SET_REPORT failed: " + n);
            try { Thread.sleep(6); } catch (InterruptedException ignored) {}
            long deadline = System.currentTimeMillis() + 150;
            while (System.currentTimeMillis() < deadline) {
                n = conn.controlTransfer(0xA1, 0x01, (3 << 8) | REPORT_ID, iface.getId(),
                        reply, reply.length, 1000);
                if (n >= 64) {
                    byte[] out = (n >= 65 && (reply[0] & 0xFF) == REPORT_ID)
                            ? Arrays.copyOfRange(reply, 1, 65)
                            : Arrays.copyOfRange(reply, 0, 64);
                    int rop = out[1] & 0xFF;
                    if (out[0] == MAGIC && (rop == (reqOp | 0x80) || rop == reqOp)) {
                        return out;
                    }
                }
                try { Thread.sleep(2); } catch (InterruptedException ignored) {}
            }
        }
        throw new IllegalStateException("no reply for op 0x" + Integer.toHexString(reqOp));
    }
}

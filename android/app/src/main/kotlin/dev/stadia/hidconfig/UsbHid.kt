package dev.stadia.hidconfig

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbInterface
import android.hardware.usb.UsbManager
import android.os.SystemClock
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/** USB host transport for the configuration HID feature report. */
object UsbHid {
    private const val REPORT_ID = 0x10
    private const val MAGIC = 0x5A
    internal const val ACTION_USB_PERMISSION = "dev.stadia.hidconfig.USB_PERMISSION"
    private const val FEATURE_REPORT = (3 shl 8) or REPORT_ID

    private data class AccessRequest(
        val id: Long,
        val device: UsbDevice,
        val intent: PendingIntent,
        val result: CompletableFuture<String>,
    )

    private var app: Context? = null
    private var access: AccessRequest? = null
    private var authorizedDevice: UsbDevice? = null
    private var hasUsbHost = false
    private var usb: UsbManager? = null
    private var conn: UsbDeviceConnection? = null
    private var iface: UsbInterface? = null
    private var device: UsbDevice? = null

    @JvmStatic
    @Synchronized
    fun init(context: Context) {
        val app = context.applicationContext
        this.app = app
        hasUsbHost = app.packageManager.hasSystemFeature(PackageManager.FEATURE_USB_HOST)
        usb = app.getSystemService(UsbManager::class.java)
    }

    /** Waits on the connection worker, independently of HID probe and transfer timeouts. */
    @JvmStatic
    fun requestAccess(): String {
        val result = CompletableFuture<String>()
        return try {
            beginAccess(result)
            result.get(2, TimeUnit.MINUTES)
        } catch (_: TimeoutException) {
            "Permission request timed out"
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            "USB access failed"
        } catch (_: RuntimeException) {
            "USB access failed"
        } finally {
            clearRequest(result)
        }
    }

    @Synchronized
    private fun beginAccess(result: CompletableFuture<String>) {
        val context = app
        val manager = usb
        val target = if (manager != null && hasUsbHost) candidate(manager) else null
        val failure =
            when {
                context == null -> "USB host not initialized"
                manager == null || !hasUsbHost -> "USB host mode is not supported on this device"
                target == null -> "Stadia controller not found on USB"
                access != null -> "USB access failed"
                else -> null
            }
        if (failure != null) {
            result.complete(failure)
            return
        }
        checkNotNull(context)
        checkNotNull(manager)
        checkNotNull(target)
        if (manager.hasPermission(target)) {
            authorizedDevice = target
            result.complete("OK")
            return
        }
        val id = SystemClock.elapsedRealtimeNanos()
        val callback =
            Intent(context, UsbPermissionReceiver::class.java).apply {
                action = ACTION_USB_PERMISSION
                data = android.net.Uri.fromParts("stadia-usb", id.toString(), null)
            }
        // The callback signals completion. UsbManager is the source of truth for the grant.
        val intent = PendingIntent.getBroadcast(context, 0, callback, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_ONE_SHOT)
        access = AccessRequest(id, target, intent, result)
        manager.requestPermission(target, intent)
    }

    @Synchronized
    internal fun permissionReturned(id: Long) {
        val pending = access?.takeIf { it.id == id } ?: return
        val status =
            try {
                val manager = usb
                when {
                    manager == null || manager.deviceList[pending.device.deviceName] != pending.device -> {
                        "Stadia controller not found on USB"
                    }

                    !manager.hasPermission(pending.device) -> {
                        "USB permission was denied. Tap USB to try again"
                    }

                    else -> {
                        authorizedDevice = pending.device
                        "OK"
                    }
                }
            } catch (_: RuntimeException) {
                "USB access failed"
            }
        pending.result.complete(status)
    }

    @Synchronized
    private fun clearRequest(result: CompletableFuture<String>) {
        val pending = access?.takeIf { it.result === result } ?: return
        access = null
        pending.intent.cancel()
    }

    @Synchronized
    internal fun cancelAccess() {
        authorizedDevice = null
        val pending = access ?: return
        clearRequest(pending.result)
        pending.result.complete("USB access failed")
    }

    @JvmStatic
    @Synchronized
    fun isOpen(): Boolean {
        try {
            if (conn != null && iface != null && attached()) return true
        } catch (_: RuntimeException) {
            // Treat platform failures like a detach.
        }
        close()
        return false
    }

    private fun known(d: UsbDevice): Boolean =
        when (d.vendorId) {
            0x18D1 -> d.productId == 0x9400
            0x057E -> d.productId == 0x2009
            0x054C -> d.productId == 0x0CE6 || d.productId == 0x05C4
            0x045E -> d.productId in intArrayOf(0x028E, 0x5D10, 0x0B13, 0x0B20)
            else -> false
        }

    private fun candidate(manager: UsbManager): UsbDevice? =
        manager.deviceList.values.firstOrNull { d ->
            known(d) &&
                (0 until d.interfaceCount).any {
                    d.getInterface(it).interfaceClass == UsbConstants.USB_CLASS_HID
                }
        }

    /** Never throws: failures are messages translated by the UI. */
    @JvmStatic
    @Synchronized
    fun open(): String =
        try {
            openInternal()
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            close()
            "USB access failed"
        } catch (_: RuntimeException) {
            close()
            "USB access failed"
        }

    private fun openInternal(): String {
        close()
        if (app == null) return "USB host not initialized"
        val manager = usb
        if (manager == null || !hasUsbHost) {
            return "USB host mode is not supported on this device"
        }
        val d = authorizedDevice ?: return "Stadia controller not found on USB"
        authorizedDevice = null
        if (manager.deviceList[d.deviceName] != d) return "Stadia controller not found on USB"
        if (!manager.hasPermission(d)) {
            return "USB permission was denied. Tap USB to try again"
        }
        for (i in 0 until d.interfaceCount) {
            val itf = d.getInterface(i)
            if (itf.interfaceClass != UsbConstants.USB_CLASS_HID) continue
            val c = manager.openDevice(d) ?: continue
            var claimed = false
            var retained = false
            try {
                claimed = c.claimInterface(itf, true)
                if (!claimed) continue
                val probe = ByteArray(65)
                probe[0] = REPORT_ID.toByte()
                probe[1] = MAGIC.toByte()
                probe[2] = 0x01 // GET_INFO
                probe[64] = (MAGIC xor 0x01).toByte()
                c.controlTransfer(0x21, 0x09, FEATURE_REPORT, itf.id, probe, probe.size, 500)
                Thread.sleep(8)
                val n = c.controlTransfer(0xA1, 0x01, FEATURE_REPORT, itf.id, probe, probe.size, 500)
                if (n >= 64 && probe[0].toInt() and 0xFF == REPORT_ID &&
                    probe[1].toInt() and 0xFF == MAGIC && probe[2].toInt() and 0xFF == 0x81 &&
                    probe[4].toInt() and 0xFF == 0x01
                ) {
                    conn = c
                    iface = itf
                    device = d
                    retained = true
                    return "OK"
                }
            } finally {
                if (!retained) release(c, if (claimed) itf else null)
            }
        }
        return "configuration HID interface not found"
    }

    private fun release(
        connection: UsbDeviceConnection,
        usbInterface: UsbInterface?,
    ) {
        if (usbInterface != null) {
            try {
                connection.releaseInterface(usbInterface)
            } catch (_: RuntimeException) {
                // The system can revoke the interface after unplugging.
            }
        }
        try {
            connection.close()
        } catch (_: RuntimeException) {
            // The handle has already been discarded.
        }
    }

    @JvmStatic
    @Synchronized
    fun close() {
        val c = conn
        val itf = iface
        conn = null
        iface = null
        device = null
        if (c != null) release(c, itf)
    }

    private fun attached(): Boolean {
        val d = device ?: return false
        return usb?.deviceList?.get(d.deviceName) == d
    }

    /** Returns null when a transfer fails, including after unplugging. */
    @JvmStatic
    @Synchronized
    fun command(frame: ByteArray?): ByteArray? =
        try {
            commandInternal(frame ?: throw IllegalArgumentException("null frame"))
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            close()
            null
        } catch (_: RuntimeException) {
            close()
            null
        }

    private fun commandInternal(frame: ByteArray): ByteArray {
        val c = conn ?: throw IllegalStateException("USB not open")
        val itf = iface ?: throw IllegalStateException("USB not open")
        if (!attached()) throw IllegalStateException("USB detached")
        val reqOp = if (frame.size > 1) frame[1].toInt() and 0xFF else 0
        val data = ByteArray(65)
        data[0] = REPORT_ID.toByte()
        System.arraycopy(frame, 0, data, 1, minOf(64, frame.size))
        val reply = ByteArray(65)
        repeat(3) {
            val sent = c.controlTransfer(0x21, 0x09, FEATURE_REPORT, itf.id, data, data.size, 1000)
            if (sent < 0) throw IllegalStateException("SET_REPORT failed: $sent")
            Thread.sleep(6)
            val deadline = SystemClock.elapsedRealtime() + 150
            while (true) {
                val remaining = deadline - SystemClock.elapsedRealtime()
                if (remaining <= 0) break
                val n = c.controlTransfer(0xA1, 0x01, FEATURE_REPORT, itf.id, reply, reply.size, remaining.toInt())
                if (n >= 64) {
                    val out =
                        if (n >= 65 && reply[0].toInt() and 0xFF == REPORT_ID) {
                            reply.copyOfRange(1, 65)
                        } else {
                            reply.copyOfRange(0, 64)
                        }
                    val rop = out[1].toInt() and 0xFF
                    if (out[0].toInt() and 0xFF == MAGIC && (rop == (reqOp or 0x80) || rop == reqOp)) {
                        return out
                    }
                }
                val pause = deadline - SystemClock.elapsedRealtime()
                if (pause > 0) Thread.sleep(minOf(2L, pause))
            }
        }
        throw IllegalStateException("no reply for op 0x${reqOp.toString(16)}")
    }

    /**
     * FIELD_RETURN lock-state probe (checks only; the burn is desktop-only).
     * Scans attached USB devices for the controller in SDP/update mode
     * (1FC9:0135 — the only mode reporting locked/unlocked, via the product
     * string), flashloader, bootloader or stock mode, without opening or
     * claiming anything. Returns tab-separated
     * `vendorId\tproductId\tproductName\tserialNumber`, or "" when no such
     * device is attached. Product/serial strings may be empty when Android
     * withholds them without USB permission — callers treat that as unknown.
     */
    @JvmStatic
    @Synchronized
    fun fuseProbe(): String {
        val manager = usb ?: return ""
        if (!hasUsbHost) return ""
        val devices = try {
            manager.deviceList.values.toList()
        } catch (_: RuntimeException) {
            return ""
        }
        fun rank(d: UsbDevice): Int = when (FuseChecks.deviceKind(d.vendorId, d.productId)) {
            FuseChecks.DeviceKind.SDP -> 0
            FuseChecks.DeviceKind.FLASHLOADER -> 1
            FuseChecks.DeviceKind.BOOTLOADER -> 2
            FuseChecks.DeviceKind.STOCK -> 3
            FuseChecks.DeviceKind.OTHER -> 4
        }
        val target = devices.filter { rank(it) < 4 }.minByOrNull { rank(it) } ?: return ""
        fun clean(value: String?): String =
            value?.replace('\t', ' ')?.replace('\n', ' ')?.trim().orEmpty()
        val product = try { clean(target.productName) } catch (_: RuntimeException) { "" }
        val serial = try {
            if (manager.hasPermission(target)) clean(target.serialNumber) else ""
        } catch (_: RuntimeException) {
            ""
        }
        return "${target.vendorId}\t${target.productId}\t$product\t$serial"
    }
}

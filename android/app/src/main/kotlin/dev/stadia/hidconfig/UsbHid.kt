package dev.stadia.hidconfig

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbEndpoint
import android.hardware.usb.UsbInterface
import android.hardware.usb.UsbManager
import android.os.SystemClock
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

object UsbHid {
    private const val REPORT_ID = 0x10
    private const val MAGIC = 0x5A
    private const val OP_SDP = 0x0A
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
    private var autoPromptedDeviceId: Int? = null
    private var authorizedDevice: UsbDevice? = null
    private var authorizedRawDevice: UsbDevice? = null
    private var hasUsbHost = false
    private var usb: UsbManager? = null
    private var conn: UsbDeviceConnection? = null
    private var iface: UsbInterface? = null
    private var device: UsbDevice? = null
    private var rawConn: UsbDeviceConnection? = null
    private var rawIface: UsbInterface? = null
    private var rawDevice: UsbDevice? = null
    private var rawIn: UsbEndpoint? = null
    private var rawOut: UsbEndpoint? = null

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
        autoPromptedDeviceId = target.deviceId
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
                        authorizedRawDevice = pending.device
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
        authorizedRawDevice = null
        val pending = access ?: return
        clearRequest(pending.result)
        pending.result.complete("USB access failed")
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

    @Synchronized
    internal fun consumeAutoConnectCandidate(): Boolean {
        val manager = usb
        if (!hasUsbHost || manager == null || attached() || access != null) return false
        val target = candidate(manager)
        if (target == null) {
            autoPromptedDeviceId = null
            return false
        }
        if (target.deviceId == autoPromptedDeviceId) return false
        autoPromptedDeviceId = target.deviceId
        return true
    }

    @Synchronized
    internal fun noteDetached(deviceId: Int) {
        if (autoPromptedDeviceId == deviceId || usb?.let(::candidate) == null) {
            autoPromptedDeviceId = null
        }
    }

    @JvmStatic
    @Synchronized
    fun hasControllerCandidate(): Boolean = hasUsbHost && usb?.let(::candidate) != null

    @JvmStatic
    @Synchronized
    fun isControllerAttached(): Boolean = attached()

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
                if (n >= 64 &&
                    probe[0].toInt() and 0xFF == REPORT_ID &&
                    probe[1].toInt() and 0xFF == MAGIC &&
                    probe[2].toInt() and 0xFF == 0x81 &&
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
        val enteringUpdateMode = reqOp == OP_SDP
        val data = ByteArray(65)
        data[0] = REPORT_ID.toByte()
        System.arraycopy(frame, 0, data, 1, minOf(64, frame.size))
        val reply = ByteArray(65)
        repeat(3) { attempt ->
            val sent = c.controlTransfer(0x21, 0x09, FEATURE_REPORT, itf.id, data, data.size, 1000)
            if (sent < 0 && enteringUpdateMode && attempt > 0) return byteArrayOf()
            if (sent < 0) throw IllegalStateException("SET_REPORT failed: $sent")
            Thread.sleep(6)
            val deadline = SystemClock.elapsedRealtime() + if (enteringUpdateMode) 500 else 150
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
                    val errorForRequest = rop == 0xFF && out[2].toInt() == 2 &&
                        (out[4].toInt() and 0xFF) == reqOp
                    if (out[0].toInt() and 0xFF == MAGIC && (rop == (reqOp or 0x80) || rop == reqOp || errorForRequest)) {
                        return out
                    }
                }
                val pause = deadline - SystemClock.elapsedRealtime()
                if (pause > 0) Thread.sleep(minOf(2L, pause))
            }
        }
        // The update-mode reboot can remove the interface before GET_REPORT.
        if (enteringUpdateMode) return byteArrayOf()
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
        val devices =
            try {
                manager.deviceList.values.toList()
            } catch (_: RuntimeException) {
                return ""
            }

        fun rank(d: UsbDevice): Int =
            when (FuseChecks.deviceKind(d.vendorId, d.productId)) {
                FuseChecks.DeviceKind.SDP -> 1
                FuseChecks.DeviceKind.FLASHLOADER -> 0
                FuseChecks.DeviceKind.BOOTLOADER -> 2
                FuseChecks.DeviceKind.STOCK -> 3
                FuseChecks.DeviceKind.OTHER ->
                    if (known(d) && d.manufacturerName.equals("Stadia", ignoreCase = true)) 4 else 5
            }
        val target = devices.minByOrNull(::rank)?.takeIf { rank(it) < 5 } ?: return ""

        fun clean(value: String?): String =
            value
                ?.replace('\t', ' ')
                ?.replace('\n', ' ')
                ?.trim()
                .orEmpty()
        val product =
            try {
                clean(target.productName)
            } catch (_: RuntimeException) {
                ""
            }
        val serial =
            try {
                if (manager.hasPermission(target)) clean(target.serialNumber) else ""
            } catch (_: RuntimeException) {
                ""
            }
        return "${target.vendorId}\t${target.productId}\t$product\t$serial"
    }

    private fun findByVidPid(
        manager: UsbManager,
        vendorId: Int,
        productId: Int,
    ): UsbDevice? =
        manager.deviceList.values.firstOrNull { d ->
            d.vendorId == vendorId &&
                d.productId == productId &&
                (0 until d.interfaceCount).any {
                    d.getInterface(it).interfaceClass == UsbConstants.USB_CLASS_HID
                }
        }

    @JvmStatic
    @Synchronized
    fun hasUsbDevice(
        vendorId: Int,
        productId: Int,
    ): Boolean {
        val manager = usb ?: return false
        if (!hasUsbHost) return false
        return try {
            findByVidPid(manager, vendorId, productId) != null
        } catch (_: RuntimeException) {
            false
        }
    }

    @JvmStatic
    @Synchronized
    fun usbDeviceProduct(
        vendorId: Int,
        productId: Int,
    ): String {
        val manager = usb ?: return ""
        if (!hasUsbHost) return ""
        return try {
            findByVidPid(manager, vendorId, productId)?.productName?.trim().orEmpty()
        } catch (_: RuntimeException) {
            ""
        }
    }

    @JvmStatic
    fun requestFlashAccess(
        vendorId: Int,
        productId: Int,
    ): String {
        val result = CompletableFuture<String>()
        return try {
            beginRawAccess(vendorId, productId, result)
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
    private fun beginRawAccess(
        vendorId: Int,
        productId: Int,
        result: CompletableFuture<String>,
    ) {
        val context = app
        val manager = usb
        val target = if (manager != null && hasUsbHost) findByVidPid(manager, vendorId, productId) else null
        val failure =
            when {
                context == null -> "USB host not initialized"
                manager == null || !hasUsbHost -> "USB host mode is not supported on this device"
                target == null -> "Stadia controller not found in update mode"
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
            authorizedRawDevice = target
            result.complete("OK")
            return
        }
        val id = SystemClock.elapsedRealtimeNanos()
        val callback =
            Intent(context, UsbPermissionReceiver::class.java).apply {
                action = ACTION_USB_PERMISSION
                data = android.net.Uri.fromParts("stadia-usb", id.toString(), null)
            }
        val intent = PendingIntent.getBroadcast(context, 0, callback, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_ONE_SHOT)
        access = AccessRequest(id, target, intent, result)
        manager.requestPermission(target, intent)
    }

    // The flashloader is a composite device: the first HID interface is
    // not necessarily the vendor one carrying reports 1-4, which is why
    // desktop and web select by usage page / declared reports.
    private fun interfaceScore(
        connection: UsbDeviceConnection,
        itf: UsbInterface,
    ): Int {
        val descriptor = ByteArray(1024)
        val n =
            try {
                connection.controlTransfer(0x81, 0x06, 0x22 shl 8, itf.id, descriptor, descriptor.size, 1000)
            } catch (_: RuntimeException) {
                -1
            }
        if (n <= 0) return 0
        var score = 0
        var usagePage = 0
        var reportId = 0
        var i = 0
        while (i < n) {
            val prefix = descriptor[i].toInt() and 0xFF
            if (prefix == 0xFE) break
            val size = when (prefix and 0x03) {
                3 -> 4
                else -> prefix and 0x03
            }
            val type = (prefix shr 2) and 0x03
            val tag = (prefix shr 4) and 0x0F
            var value = 0
            for (j in 0 until size) {
                if (i + 1 + j < n) value = value or ((descriptor[i + 1 + j].toInt() and 0xFF) shl (8 * j))
            }
            if (type == 1 && tag == 0) usagePage = value
            if (type == 1 && tag == 8) reportId = value
            if (type == 0 && usagePage == 0xFF00) {
                if (tag == 9 && (reportId == 1 || reportId == 2)) score += 2
                if (tag == 8 && (reportId == 3 || reportId == 4)) score += 2
            }
            i += 1 + size
        }
        return score
    }

    @JvmStatic
    @Synchronized
    fun openRawHid(
        vendorId: Int,
        productId: Int,
    ): String {
        closeRawHid()
        val manager = usb ?: return "USB host not initialized"
        if (!hasUsbHost) return "USB host mode is not supported on this device"
        val d =
            authorizedRawDevice?.takeIf {
                it.vendorId == vendorId && it.productId == productId && manager.deviceList[it.deviceName] == it
            } ?: findByVidPid(manager, vendorId, productId)
                ?: return "USB device not found"
        authorizedRawDevice = null
        if (!manager.hasPermission(d)) return "USB permission was denied"
        val c = manager.openDevice(d) ?: return "USB device not found"
        var retained = false
        try {
            val interfaces =
                (0 until d.interfaceCount)
                    .map { d.getInterface(it) }
                    .filter { it.interfaceClass == UsbConstants.USB_CLASS_HID }
                    .sortedByDescending { interfaceScore(c, it) }
            for (itf in interfaces) {
                var epIn: UsbEndpoint? = null
                var epOut: UsbEndpoint? = null
                for (e in 0 until itf.endpointCount) {
                    val ep = itf.getEndpoint(e)
                    if (ep.type == UsbConstants.USB_ENDPOINT_XFER_INT) {
                        if (ep.direction == UsbConstants.USB_DIR_IN && epIn == null) {
                            epIn = ep
                        } else if (ep.direction == UsbConstants.USB_DIR_OUT && epOut == null) {
                            epOut = ep
                        }
                    }
                }
                if (epIn == null) continue
                if (!c.claimInterface(itf, true)) continue
                rawConn = c
                rawIface = itf
                rawDevice = d
                rawIn = epIn
                rawOut = epOut
                retained = true
                return "OK"
            }
            return "HID interface not found"
        } finally {
            if (!retained) release(c, null)
        }
    }

    @JvmStatic
    @Synchronized
    fun writeRawHid(report: ByteArray?): String {
        val c = rawConn ?: return "raw HID not open"
        val itf = rawIface ?: return "raw HID not open"
        val data = report ?: return "empty report"
        if (data.isEmpty()) return "empty report"
        return try {
            val out = rawOut
            if (out != null) {
                var sent = 0
                while (sent < data.size) {
                    val rc = c.bulkTransfer(out, data, sent, data.size - sent, 5000)
                    if (rc <= 0) return "HID write failed: $rc"
                    sent += rc
                }
                "OK"
            } else {
                val value = (2 shl 8) or (data[0].toInt() and 0xFF)
                val rc = c.controlTransfer(0x21, 0x09, value, itf.id, data, data.size, 5000)
                if (rc == data.size) "OK" else "HID write failed: $rc"
            }
        } catch (_: RuntimeException) {
            "HID write failed"
        }
    }

    @JvmStatic
    @Synchronized
    fun readRawHid(timeoutMs: Int): ByteArray? {
        val c = rawConn ?: return null
        val epIn = rawIn ?: return null
        return try {
            val deadline = SystemClock.elapsedRealtime() + timeoutMs.coerceAtLeast(1)
            fun packet(): ByteArray? {
                val remaining = (deadline - SystemClock.elapsedRealtime()).toInt()
                if (remaining <= 0) return null
                val buf = ByteArray(epIn.maxPacketSize.coerceAtLeast(64))
                val n = c.bulkTransfer(epIn, buf, buf.size, remaining)
                return if (n > 0) buf.copyOf(n) else null
            }
            val first = packet() ?: return null
            // Flashloader frames declare their length in the header and
            // arrive split over 64-byte interrupt packets; desktop and
            // web get whole reports from the OS, Android must reassemble.
            val isFlashloader = rawDevice?.vendorId == 0x15A2 && rawDevice?.productId == 0x0073
            if (!isFlashloader || first.size < 4) return first
            val size = (first[2].toInt() and 0xFF) or ((first[3].toInt() and 0xFF) shl 8)
            val total = 4 + size
            if (first.size >= total) return first
            val frame = java.io.ByteArrayOutputStream()
            frame.write(first)
            while (frame.size() < total) {
                val next = packet() ?: return null
                frame.write(next)
            }
            frame.toByteArray()
        } catch (_: RuntimeException) {
            null
        }
    }

    @JvmStatic
    @Synchronized
    fun closeRawHid() {
        val c = rawConn
        val itf = rawIface
        rawConn = null
        rawIface = null
        rawDevice = null
        rawIn = null
        rawOut = null
        if (c != null) release(c, itf)
    }
}

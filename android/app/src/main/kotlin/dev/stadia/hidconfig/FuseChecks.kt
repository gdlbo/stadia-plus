package dev.stadia.hidconfig

/**
 * FIELD_RETURN unlock *checks* for Android — detection only, no fuse burning.
 *
 * Mirrors `stadia_core::fuse_checks` (shared/core) so the phone and the
 * desktop agree: the lock state is known only in SDP/update mode
 * (1FC9:0135), from the boot ROM product string — `FR Blank` unlocked,
 * `SP/SE Blank` locked, anything else unknown. Outside SDP the state is
 * unknown, never a guess. The burn itself is a desktop-only step done from the
 * Stadia+ desktop app; Android and web only check the state.
 */
object FuseChecks {
    const val SDP_VENDOR = 0x1FC9
    const val SDP_PRODUCT = 0x0135
    const val FLASHLOADER_VENDOR = 0x15A2
    const val FLASHLOADER_PRODUCT = 0x0073
    const val STOCK_VENDOR = 0x18D1
    const val STOCK_PRODUCT = 0x9400
    const val BOOTLOADER_PRODUCT = 0x946B

    /** Serial prefixes 91–94 are engineering samples: never unlock. */
    val FORBIDDEN_SERIAL_PREFIXES = setOf("91", "92", "93", "94")

    const val MIN_BATTERY_PERCENT = 30

    enum class UnlockState { LOCKED, UNLOCKED, UNKNOWN }

    enum class DeviceKind { SDP, FLASHLOADER, STOCK, BOOTLOADER, OTHER }

    enum class SerialVerdict { ALLOWED, FORBIDDEN, UNKNOWN }

    enum class PreflightVerdict { READY, ALREADY_UNLOCKED, BLOCKED, NOT_IN_SDP }

    enum class PostCheck {
        CONFIRMED_UNLOCKED, STILL_LOCKED, UNKNOWN_STATE,
        NOT_RECONNECTED_IN_SDP, DIFFERENT_CONTROLLER,
    }

    data class ObservedDevice(
        val vendorId: Int,
        val productId: Int,
        val productString: String?,
        val serialNumber: String?,
    ) {
        val kind: DeviceKind get() = deviceKind(vendorId, productId)
        val unlockState: UnlockState
            get() = if (kind == DeviceKind.SDP) {
                unlockStateFromProduct(productString)
            } else {
                UnlockState.UNKNOWN
            }
    }

    fun deviceKind(vendorId: Int, productId: Int): DeviceKind = when {
        vendorId == SDP_VENDOR && productId == SDP_PRODUCT -> DeviceKind.SDP
        vendorId == FLASHLOADER_VENDOR && productId == FLASHLOADER_PRODUCT -> DeviceKind.FLASHLOADER
        vendorId == STOCK_VENDOR && productId == STOCK_PRODUCT -> DeviceKind.STOCK
        vendorId == STOCK_VENDOR && productId == BOOTLOADER_PRODUCT -> DeviceKind.BOOTLOADER
        else -> DeviceKind.OTHER
    }

    /** Contradictory strings are unknown, never unlocked. */
    fun unlockStateFromProduct(product: String?): UnlockState {
        val text = product?.lowercase().orEmpty()
        val unlocked = "fr blank" in text || "field return" in text
        val locked = "sp blank" in text || "se blank" in text
        return when {
            unlocked && !locked -> UnlockState.UNLOCKED
            locked && !unlocked -> UnlockState.LOCKED
            else -> UnlockState.UNKNOWN
        }
    }

    fun classifySerial(serial: String?): SerialVerdict {
        val prefix = serial?.trim()?.take(2).orEmpty()
        if (prefix.length != 2 || !prefix.all { it.isDigit() }) return SerialVerdict.UNKNOWN
        return if (prefix in FORBIDDEN_SERIAL_PREFIXES) SerialVerdict.FORBIDDEN else SerialVerdict.ALLOWED
    }

    /**
     * Overall preflight answer. [serialNumber] may come from an earlier
     * stock-mode reading (SDP may not expose one); null fails closed.
     * Unknown battery only warns (SDP has no telemetry), known-low blocks
     * unless charging.
     */
    fun preflight(
        device: ObservedDevice?,
        serialNumber: String?,
        batteryPercent: Int?,
        charging: Boolean?,
        irreversibilityAcknowledged: Boolean,
    ): PreflightVerdict {
        if (device == null || device.kind != DeviceKind.SDP) return PreflightVerdict.NOT_IN_SDP
        val state = device.unlockState
        if (state == UnlockState.UNLOCKED) return PreflightVerdict.ALREADY_UNLOCKED
        if (state != UnlockState.LOCKED) return PreflightVerdict.BLOCKED
        if (classifySerial(serialNumber ?: device.serialNumber) != SerialVerdict.ALLOWED) {
            return PreflightVerdict.BLOCKED
        }
        if (batteryPercent != null && batteryPercent < MIN_BATTERY_PERCENT && charging != true) {
            return PreflightVerdict.BLOCKED
        }
        if (!irreversibilityAcknowledged) return PreflightVerdict.BLOCKED
        return PreflightVerdict.READY
    }

    /** Confirmation is only ever `FR Blank` in SDP after reconnecting. */
    fun postCheck(serialBefore: String?, after: ObservedDevice?): PostCheck {
        if (after == null) return PostCheck.NOT_RECONNECTED_IN_SDP
        val before = serialBefore?.trim()?.takeIf { it.isNotEmpty() }
        val now = after.serialNumber?.trim()?.takeIf { it.isNotEmpty() }
        if (before != null && now != null && before != now) return PostCheck.DIFFERENT_CONTROLLER
        if (after.kind != DeviceKind.SDP) return PostCheck.NOT_RECONNECTED_IN_SDP
        return when (after.unlockState) {
            UnlockState.UNLOCKED -> PostCheck.CONFIRMED_UNLOCKED
            UnlockState.LOCKED -> PostCheck.STILL_LOCKED
            UnlockState.UNKNOWN -> PostCheck.UNKNOWN_STATE
        }
    }
}

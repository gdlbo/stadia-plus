package dev.stadia.hidconfig

/**
 * USB device kinds for the FIELD_RETURN unlock check. The verdict logic
 * itself lives in Rust (`stadia_core::fuse_checks`, shared with desktop);
 * Kotlin only ranks attached devices for the probe in [UsbHid.fuseProbe].
 */
object FuseChecks {
    const val SDP_VENDOR = 0x1FC9
    const val SDP_PRODUCT = 0x0135
    const val FLASHLOADER_VENDOR = 0x15A2
    const val FLASHLOADER_PRODUCT = 0x0073
    const val STOCK_VENDOR = 0x18D1
    const val STOCK_PRODUCT = 0x9400
    const val BOOTLOADER_PRODUCT = 0x946B

    enum class DeviceKind { SDP, FLASHLOADER, STOCK, BOOTLOADER, OTHER }

    fun deviceKind(
        vendorId: Int,
        productId: Int,
    ): DeviceKind =
        when {
            vendorId == SDP_VENDOR && productId == SDP_PRODUCT -> DeviceKind.SDP
            vendorId == FLASHLOADER_VENDOR && productId == FLASHLOADER_PRODUCT -> DeviceKind.FLASHLOADER
            vendorId == STOCK_VENDOR && productId == STOCK_PRODUCT -> DeviceKind.STOCK
            vendorId == STOCK_VENDOR && productId == BOOTLOADER_PRODUCT -> DeviceKind.BOOTLOADER
            else -> DeviceKind.OTHER
        }
}

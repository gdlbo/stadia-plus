package dev.stadia.hidconfig

import org.junit.Assert.assertEquals
import org.junit.Test

class FuseChecksTest {
    private fun sdp(product: String?, serial: String? = "1234567890") =
        FuseChecks.ObservedDevice(0x1FC9, 0x0135, product, serial)

    @Test
    fun productParsing() {
        assertEquals(FuseChecks.UnlockState.UNLOCKED, FuseChecks.unlockStateFromProduct("FR Blank RT Family"))
        assertEquals(FuseChecks.UnlockState.LOCKED, FuseChecks.unlockStateFromProduct("SP Blank RT Family"))
        assertEquals(FuseChecks.UnlockState.LOCKED, FuseChecks.unlockStateFromProduct("SE Blank RT Family"))
        assertEquals(FuseChecks.UnlockState.UNKNOWN, FuseChecks.unlockStateFromProduct("FR Blank SP Blank"))
        assertEquals(FuseChecks.UnlockState.UNKNOWN, FuseChecks.unlockStateFromProduct(null))
    }

    @Test
    fun stateOnlyInSdp() {
        val stock = FuseChecks.ObservedDevice(0x18D1, 0x9400, "FR Blank", null)
        assertEquals(FuseChecks.UnlockState.UNKNOWN, stock.unlockState)
    }

    @Test
    fun serialGuard() {
        assertEquals(FuseChecks.SerialVerdict.FORBIDDEN, FuseChecks.classifySerial("91ABC"))
        assertEquals(FuseChecks.SerialVerdict.FORBIDDEN, FuseChecks.classifySerial("94ABC"))
        assertEquals(FuseChecks.SerialVerdict.ALLOWED, FuseChecks.classifySerial("12ABC"))
        assertEquals(FuseChecks.SerialVerdict.UNKNOWN, FuseChecks.classifySerial(null))
        assertEquals(FuseChecks.SerialVerdict.UNKNOWN, FuseChecks.classifySerial("AB123"))
    }

    @Test
    fun preflightVerdicts() {
        val locked = sdp("SP Blank RT Family")
        assertEquals(
            FuseChecks.PreflightVerdict.READY,
            FuseChecks.preflight(locked, null, 87, false, true),
        )
        assertEquals(
            FuseChecks.PreflightVerdict.BLOCKED,
            FuseChecks.preflight(locked, null, 87, false, false),
        )
        assertEquals(
            FuseChecks.PreflightVerdict.BLOCKED,
            FuseChecks.preflight(sdp("SP Blank", "91ABC"), null, 87, false, true),
        )
        assertEquals(
            FuseChecks.PreflightVerdict.ALREADY_UNLOCKED,
            FuseChecks.preflight(sdp("FR Blank"), null, null, null, false),
        )
        assertEquals(
            FuseChecks.PreflightVerdict.NOT_IN_SDP,
            FuseChecks.preflight(null, null, null, null, false),
        )
    }

    @Test
    fun postCheckVerdicts() {
        assertEquals(
            FuseChecks.PostCheck.CONFIRMED_UNLOCKED,
            FuseChecks.postCheck("123", sdp("FR Blank", "123")),
        )
        assertEquals(
            FuseChecks.PostCheck.STILL_LOCKED,
            FuseChecks.postCheck("123", sdp("SP Blank", "123")),
        )
        assertEquals(
            FuseChecks.PostCheck.DIFFERENT_CONTROLLER,
            FuseChecks.postCheck("123", sdp("FR Blank", "456")),
        )
        assertEquals(
            FuseChecks.PostCheck.NOT_RECONNECTED_IN_SDP,
            FuseChecks.postCheck("123", null),
        )
    }
}

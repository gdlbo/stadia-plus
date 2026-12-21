package dev.stadia.hidconfig.bluetooth

import android.Manifest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BluetoothStateTest {
    @Test
    fun bluetoothPermissionsMatchAndroidVersion() {
        for (sdk in 26..30) {
            assertArrayEquals(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION), bluetoothPermissions(sdk))
        }
        for (sdk in 31..37) {
            assertArrayEquals(
                arrayOf(Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT),
                bluetoothPermissions(sdk),
            )
        }
    }

    @Test
    fun preflightReportsTheFirstBlockingCondition() {
        val unsupported = BluetoothSnapshot(supported = false, permitted = false)
        val missingPermission = unsupported.copy(supported = true)
        val disabled = missingPermission.copy(permitted = true)
        assertEquals(BluetoothStatus.UNSUPPORTED, unsupported.status)
        assertEquals(BluetoothStatus.MISSING_PERMISSION, missingPermission.status)
        assertEquals(BluetoothStatus.DISABLED, disabled.status)
        assertEquals(BluetoothStatus.READY, disabled.copy(enabled = true).status)
    }

    @Test
    fun locationOnlyBlocksLegacyUnbondedScanning() {
        val legacy = BluetoothSnapshot(true, true, enabled = true, scanRequiresLocation = true, locationEnabled = false)
        assertEquals(BluetoothStatus.LOCATION_DISABLED, legacy.status)
        assertEquals(BluetoothStatus.READY, legacy.copy(locationEnabled = true).status)
        assertEquals(BluetoothStatus.READY, legacy.copy(hasBondedController = true).status)
        assertEquals(BluetoothStatus.READY, legacy.copy(scanRequiresLocation = false).status)
    }

    @Test
    fun permissionPromptIsSingleFlightAndDenialOpensSettings() {
        val connect = BluetoothIntent.ConnectRequested(BluetoothStatus.MISSING_PERMISSION)
        val prompt = reduceBluetooth(BluetoothState(), connect)
        assertEquals(BluetoothEffect.REQUEST_PERMISSIONS, prompt.effect)
        assertNull(reduceBluetooth(prompt.state, connect).effect)

        val denied =
            reduceBluetooth(prompt.state, BluetoothIntent.PromptReturned(BluetoothStatus.MISSING_PERMISSION, permanentlyDenied = true))
        assertEquals(BluetoothEffect.OPEN_APP_SETTINGS, denied.effect)
        assertNull(reduceBluetooth(denied.state, connect).effect)
        val settingsReturned = reduceBluetooth(denied.state, BluetoothIntent.PromptReturned(BluetoothStatus.MISSING_PERMISSION))
        assertEquals(BluetoothStatus.MISSING_PERMISSION, settingsReturned.result)
        assertEquals(BluetoothState(), settingsReturned.state)
    }

    @Test
    fun deniedPermissionCompletesTheRequestAndAllowsRetry() {
        val connect = BluetoothIntent.ConnectRequested(BluetoothStatus.MISSING_PERMISSION)
        val prompt = reduceBluetooth(BluetoothState(), connect)
        val retry = reduceBluetooth(prompt.state, BluetoothIntent.PromptReturned(BluetoothStatus.MISSING_PERMISSION))
        assertEquals(BluetoothState(), retry.state)
        assertNull(retry.effect)
        assertEquals(BluetoothStatus.MISSING_PERMISSION, retry.result)
        assertEquals(BluetoothEffect.REQUEST_PERMISSIONS, reduceBluetooth(retry.state, connect).effect)
    }

    @Test
    fun consentContinuesThroughRadioAndLegacyLocationSettings() {
        val permission = reduceBluetooth(BluetoothState(), BluetoothIntent.ConnectRequested(BluetoothStatus.LOCATION_PERMISSION_MISSING))
        val radio = reduceBluetooth(permission.state, BluetoothIntent.PromptReturned(BluetoothStatus.DISABLED))
        assertEquals(BluetoothEffect.ENABLE_RADIO, radio.effect)
        val location = reduceBluetooth(radio.state, BluetoothIntent.PromptReturned(BluetoothStatus.LOCATION_DISABLED))
        assertEquals(BluetoothEffect.OPEN_LOCATION_SETTINGS, location.effect)
        val ready = reduceBluetooth(location.state, BluetoothIntent.PromptReturned(BluetoothStatus.READY))
        assertEquals(BluetoothStatus.READY, ready.result)
        assertNull(ready.effect)
    }

    @Test
    fun turningDownTheRadioPromptDoesNotOpenItAgain() {
        val prompt = reduceBluetooth(BluetoothState(), BluetoothIntent.ConnectRequested(BluetoothStatus.DISABLED))
        val declined = reduceBluetooth(prompt.state, BluetoothIntent.PromptReturned(BluetoothStatus.DISABLED))
        assertEquals(BluetoothStatus.DISABLED, declined.result)
        assertNull(declined.effect)
    }
}

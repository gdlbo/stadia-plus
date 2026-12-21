package dev.stadia.hidconfig.bluetooth

import android.Manifest
import android.annotation.SuppressLint
import android.os.Build

internal fun bluetoothScanRequiresLocation(sdk: Int): Boolean = sdk < Build.VERSION_CODES.S

// Match the runtime SDK passed by BluetoothController while keeping the policy JVM-testable.
@SuppressLint("InlinedApi")
internal fun bluetoothPermissions(sdk: Int): Array<String> =
    if (sdk >= Build.VERSION_CODES.S) {
        arrayOf(Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT)
    } else {
        arrayOf(Manifest.permission.ACCESS_FINE_LOCATION)
    }

internal enum class BluetoothStatus(
    val nativeCode: String,
) {
    READY("ok"),
    UNSUPPORTED("no-ble"),
    MISSING_PERMISSION("permission"),
    DISABLED("bt-off"),
    LOCATION_DISABLED("location-off"),
    LOCATION_PERMISSION_MISSING("location-permission"),
    TIMED_OUT("permission-timeout"),
    UNAVAILABLE("unavailable"),
}

internal data class BluetoothSnapshot(
    val supported: Boolean,
    val permitted: Boolean,
    val enabled: Boolean = false,
    val hasBondedController: Boolean = false,
    val scanRequiresLocation: Boolean = false,
    val locationEnabled: Boolean = true,
) {
    val status: BluetoothStatus
        get() =
            when {
                !supported -> BluetoothStatus.UNSUPPORTED
                !permitted -> BluetoothStatus.MISSING_PERMISSION
                !enabled -> BluetoothStatus.DISABLED
                scanRequiresLocation && !hasBondedController && !locationEnabled -> BluetoothStatus.LOCATION_DISABLED
                else -> BluetoothStatus.READY
            }
}

internal enum class BluetoothEffect {
    REQUEST_PERMISSIONS,
    ENABLE_RADIO,
    OPEN_LOCATION_SETTINGS,
    OPEN_APP_SETTINGS,
}

internal sealed interface BluetoothIntent {
    data class ConnectRequested(
        val status: BluetoothStatus,
    ) : BluetoothIntent

    data class PromptReturned(
        val status: BluetoothStatus,
        val permanentlyDenied: Boolean = false,
    ) : BluetoothIntent
}

internal data class BluetoothState(
    val pending: BluetoothEffect? = null,
)

internal data class BluetoothTransition(
    val state: BluetoothState,
    val effect: BluetoothEffect? = null,
    val result: BluetoothStatus? = null,
)

private fun effectFor(status: BluetoothStatus): BluetoothEffect? =
    when (status) {
        BluetoothStatus.MISSING_PERMISSION, BluetoothStatus.LOCATION_PERMISSION_MISSING -> BluetoothEffect.REQUEST_PERMISSIONS
        BluetoothStatus.DISABLED -> BluetoothEffect.ENABLE_RADIO
        BluetoothStatus.LOCATION_DISABLED -> BluetoothEffect.OPEN_LOCATION_SETTINGS
        else -> null
    }

private fun BluetoothStatus.advance(effect: BluetoothEffect?): BluetoothTransition =
    BluetoothTransition(BluetoothState(effect), effect, result = if (effect == null) this else null)

/** Each callback continues the same user request, or completes it after refusal. */
internal fun reduceBluetooth(
    state: BluetoothState,
    intent: BluetoothIntent,
): BluetoothTransition =
    when (intent) {
        is BluetoothIntent.ConnectRequested -> {
            if (state.pending != null) {
                BluetoothTransition(state)
            } else {
                intent.status.advance(effectFor(intent.status))
            }
        }

        is BluetoothIntent.PromptReturned -> {
            if (state.pending == null) {
                BluetoothTransition(state)
            } else {
                val next = effectFor(intent.status)
                val effect =
                    when {
                        intent.permanentlyDenied && state.pending == BluetoothEffect.REQUEST_PERMISSIONS -> {
                            BluetoothEffect.OPEN_APP_SETTINGS
                        }

                        state.pending == next -> {
                            null
                        }

                        state.pending == BluetoothEffect.OPEN_APP_SETTINGS && next == BluetoothEffect.REQUEST_PERMISSIONS -> {
                            null
                        }

                        else -> {
                            next
                        }
                    }
                intent.status.advance(effect)
            }
        }
    }

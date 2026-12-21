package dev.stadia.hidconfig.bluetooth

import android.Manifest
import android.app.Activity
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.content.Intent
import android.content.pm.PackageManager
import android.location.LocationManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/** Owns Android permissions and prompts. Rust owns the BLE link and protocol. */
internal class BluetoothController(
    private val activity: Activity,
    private val publishBondedAddress: (String) -> Unit,
) {
    private val permissions = bluetoothPermissions(Build.VERSION.SDK_INT)

    // The reducer and Android effects run on the Activity's main thread.
    private var state = BluetoothState()
    private var request: CompletableFuture<BluetoothStatus>? = null

    private fun missingPermission() =
        if (bluetoothScanRequiresLocation(
                Build.VERSION.SDK_INT,
            )
        ) {
            BluetoothStatus.LOCATION_PERMISSION_MISSING
        } else {
            BluetoothStatus.MISSING_PERMISSION
        }

    fun preflight(): BluetoothStatus =
        try {
            val status = snapshot().status
            if (status == BluetoothStatus.MISSING_PERMISSION) missingPermission() else status
        } catch (_: SecurityException) {
            missingPermission()
        } catch (error: IllegalStateException) {
            Log.w(TAG, "Bluetooth service unavailable", error)
            BluetoothStatus.UNAVAILABLE
        }

    /** Called by the connection worker. The Android UI thread remains free to show prompts. */
    fun requestAccess(): BluetoothStatus {
        val result = CompletableFuture<BluetoothStatus>()
        activity.runOnUiThread {
            if (request != null || activity.isFinishing || activity.isDestroyed) {
                result.complete(BluetoothStatus.UNAVAILABLE)
            } else {
                request = result
                dispatch(BluetoothIntent.ConnectRequested(preflight()))
            }
        }
        return try {
            result.get(2, TimeUnit.MINUTES)
        } catch (_: TimeoutException) {
            abandon(result, BluetoothStatus.TIMED_OUT)
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            abandon(result, BluetoothStatus.UNAVAILABLE)
        }
    }

    private fun abandon(
        result: CompletableFuture<BluetoothStatus>,
        status: BluetoothStatus,
    ): BluetoothStatus {
        // Keep the prompt marked active until its callback arrives to prevent overlapping system dialogs.
        result.complete(status)
        return status
    }

    fun cancel() {
        finish(BluetoothStatus.UNAVAILABLE)
    }

    fun refreshBondedAddress() {
        val address =
            try {
                bondedAddress(adapter())
            } catch (_: SecurityException) {
                // A grant can be revoked between the permission check and the getter.
                null
            } catch (error: IllegalStateException) {
                Log.w(TAG, "Cannot refresh bonded controllers", error)
                null
            }
        publishBondedAddress(address.orEmpty())
    }

    fun permissionsReturned(
        requestCode: Int,
        grantResults: IntArray,
    ) {
        if (requestCode != REQUEST_PERMISSIONS) return
        val permanentlyDenied =
            grantResults.isNotEmpty() &&
                permissions.any {
                    !isGranted(it) && !activity.shouldShowRequestPermissionRationale(it)
                }
        returned(permanentlyDenied)
    }

    fun activityResult(requestCode: Int) {
        if (requestCode != REQUEST_SYSTEM_ACTIVITY) return
        returned()
    }

    private fun returned(permanentlyDenied: Boolean = false) {
        if (request?.isDone != false) {
            finish(BluetoothStatus.UNAVAILABLE)
        } else {
            dispatch(BluetoothIntent.PromptReturned(preflight(), permanentlyDenied))
        }
    }

    private fun snapshot(): BluetoothSnapshot {
        if (!activity.packageManager.hasSystemFeature(PackageManager.FEATURE_BLUETOOTH_LE)) {
            return BluetoothSnapshot(supported = false, permitted = false)
        }
        if (!permissions.all(::isGranted)) return BluetoothSnapshot(supported = true, permitted = false)
        val adapter = adapter() ?: return BluetoothSnapshot(supported = false, permitted = true)
        val enabled = adapter.isEnabled
        val bonded = if (enabled) bondedAddress(adapter) else null
        publishBondedAddress(bonded.orEmpty())
        val legacyScan = bluetoothScanRequiresLocation(Build.VERSION.SDK_INT)
        return BluetoothSnapshot(
            supported = true,
            permitted = true,
            enabled = enabled,
            hasBondedController = bonded != null,
            scanRequiresLocation = legacyScan,
            locationEnabled = !legacyScan || !enabled || bonded != null || locationEnabled(),
        )
    }

    private fun adapter(): BluetoothAdapter? = activity.getSystemService(BluetoothManager::class.java)?.adapter

    private fun isGranted(permission: String): Boolean = activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun bondedAddress(adapter: BluetoothAdapter?): String? {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
            !isGranted(Manifest.permission.BLUETOOTH_CONNECT)
        ) {
            return null
        }
        return try {
            adapter
                ?.bondedDevices
                ?.firstOrNull { it.name?.startsWith("Stadia") == true }
                ?.address
        } catch (_: SecurityException) {
            null
        }
    }

    @Suppress("DEPRECATION")
    private fun locationEnabled(): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            activity.getSystemService(LocationManager::class.java)?.isLocationEnabled == true
        } else {
            Settings.Secure.getInt(
                activity.contentResolver,
                Settings.Secure.LOCATION_MODE,
                Settings.Secure.LOCATION_MODE_OFF,
            ) != Settings.Secure.LOCATION_MODE_OFF
        }

    private fun dispatch(intent: BluetoothIntent) {
        val transition = reduceBluetooth(state, intent)
        state = transition.state
        transition.result?.let(::finish)
        transition.effect?.let(::perform)
    }

    private fun finish(status: BluetoothStatus) {
        val result = request
        request = null
        state = BluetoothState()
        result?.complete(status)
    }

    @Suppress("DEPRECATION") // NativeActivity uses platform activity and permission results.
    private fun perform(effect: BluetoothEffect) {
        if (activity.isFinishing || activity.isDestroyed) {
            finish(BluetoothStatus.UNAVAILABLE)
            return
        }
        try {
            when (effect) {
                BluetoothEffect.REQUEST_PERMISSIONS -> {
                    activity.requestPermissions(permissions, REQUEST_PERMISSIONS)
                }

                BluetoothEffect.ENABLE_RADIO -> {
                    activity.startActivityForResult(Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE), REQUEST_SYSTEM_ACTIVITY)
                }

                BluetoothEffect.OPEN_LOCATION_SETTINGS -> {
                    activity.startActivityForResult(Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS), REQUEST_SYSTEM_ACTIVITY)
                }

                BluetoothEffect.OPEN_APP_SETTINGS -> {
                    activity.startActivityForResult(
                        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", activity.packageName, null)),
                        REQUEST_SYSTEM_ACTIVITY,
                    )
                }
            }
        } catch (error: SecurityException) {
            finish(preflight())
            Log.w(TAG, "Bluetooth permission changed while opening $effect", error)
        } catch (error: android.content.ActivityNotFoundException) {
            finish(BluetoothStatus.UNAVAILABLE)
            Log.w(TAG, "Cannot open Bluetooth prompt: $effect", error)
        }
    }

    private companion object {
        const val TAG = "StadiaBluetooth"
        const val REQUEST_PERMISSIONS = 1
        const val REQUEST_SYSTEM_ACTIVITY = 2
    }
}

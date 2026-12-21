package com.nonpolynomial.btleplug.android.impl

import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.os.ParcelUuid
import android.bluetooth.le.ScanFilter as AndroidScanFilter

@Suppress("unused", "DEPRECATION")
class Adapter {
    private var handle: Long = 0
    private val callback =
        object : ScanCallback() {
            override fun onScanResult(
                callbackType: Int,
                result: ScanResult,
            ) {
                reportScanResult(result)
            }
        }

    @SuppressLint("MissingPermission")
    fun startScan(filter: ScanFilter) {
        val adapter =
            BluetoothAdapter.getDefaultAdapter()
                ?: throw RuntimeException("No bluetooth adapter available")
        val uuids = filter.getUuids()
        val filters =
            if (uuids.isEmpty()) {
                null
            } else {
                uuids.map { uuid ->
                    AndroidScanFilter.Builder().setServiceUuid(ParcelUuid.fromString(uuid)).build()
                }
            }
        val settings =
            ScanSettings
                .Builder()
                .setCallbackType(ScanSettings.CALLBACK_TYPE_ALL_MATCHES)
                .setLegacy(false)
                .build()
        val scanner =
            adapter.bluetoothLeScanner
                ?: throw RuntimeException("No bluetooth scanner available for adapter")
        scanner.startScan(filters, settings, callback)
    }

    @SuppressLint("MissingPermission")
    fun stopScan() {
        BluetoothAdapter.getDefaultAdapter()?.bluetoothLeScanner?.stopScan(callback)
    }

    private external fun reportScanResult(result: ScanResult)

    external fun onConnectionStateChanged(
        address: String,
        connected: Boolean,
    )
}

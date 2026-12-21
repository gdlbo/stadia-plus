package dev.stadia.hidconfig

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

internal class UsbPermissionReceiver : BroadcastReceiver() {
    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        if (intent.action != UsbHid.ACTION_USB_PERMISSION) return
        val requestId = intent.data?.schemeSpecificPart?.toLongOrNull() ?: return
        UsbHid.permissionReturned(requestId)
    }
}

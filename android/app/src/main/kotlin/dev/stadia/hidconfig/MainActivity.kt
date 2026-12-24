package dev.stadia.hidconfig

import com.google.androidgamesdk.GameActivity
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Configuration
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.os.Bundle
import android.net.Uri
import android.provider.OpenableColumns
import android.view.KeyEvent
import android.view.DragEvent
import android.view.MotionEvent
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import dev.stadia.hidconfig.appearance.WindowAppearance
import dev.stadia.hidconfig.bluetooth.BluetoothController
import dev.stadia.hidconfig.input.GamepadInput
import dev.stadia.hidconfig.platform.BackHandler
import dev.stadia.hidconfig.platform.NativeBridge
import dev.stadia.hidconfig.platform.PlatformActions
import dev.stadia.hidconfig.settings.AppLanguage
import dev.stadia.hidconfig.settings.UiPreferences

class MainActivity : GameActivity() {
    private lateinit var appearance: WindowAppearance
    private lateinit var bluetooth: BluetoothController
    private lateinit var gamepad: GamepadInput
    private lateinit var actions: PlatformActions
    private lateinit var backHandler: BackHandler
    private var usbReceiverRegistered = false
    private val usbReceiver =
        object : BroadcastReceiver() {
            override fun onReceive(
                context: Context,
                intent: Intent,
            ) {
                when (intent.action) {
                    UsbManager.ACTION_USB_DEVICE_ATTACHED -> tryAutoConnectUsb()
                    UsbManager.ACTION_USB_DEVICE_DETACHED -> {
                        val device =
                            IntentCompat.getParcelableExtra(
                                intent,
                                UsbManager.EXTRA_DEVICE,
                                UsbDevice::class.java,
                            )
                        UsbHid.noteDetached(device?.deviceId ?: -1)
                    }
                }
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Push preferences/language before super.onCreate starts the
        // native thread: android_main reads them at startup, and the
        // bridge setters only store values until attach() below.
        val preferences = UiPreferences(this)
        val language = AppLanguage.resolve(this, preferences)
        val saved = preferences.read().copy(language = language)
        NativeBridge.preferences(saved)
        // Attach before the native thread starts, so Rust's first
        // can-go-back push cannot land with nothing attached.
        backHandler = BackHandler(this)
        NativeBridge.attachBackHandler(backHandler)
        // Shortcut destination, fresh create only: recreation
        // redelivers the intent, and restored UI state must win.
        if (savedInstanceState == null) {
            shortcutDestination(intent)?.let(NativeBridge::openDestination)
        }
        super.onCreate(savedInstanceState)
        appearance =
            WindowAppearance(
                this,
                NativeBridge::setSystemDark,
                NativeBridge::setSystemAccents,
                NativeBridge::setFontScale,
            )
        bluetooth = BluetoothController(this, NativeBridge::setBleAddress)
        gamepad = GamepadInput(this, NativeBridge::gamepad)
        actions = PlatformActions(this, preferences, appearance, bluetooth)
        UsbHid.init(applicationContext)
        NativeBridge.attach(actions, UsbHid::class.java)
        window.decorView.setOnDragListener { _, event ->
            when (event.action) {
                DragEvent.ACTION_DRAG_STARTED -> NativeBridge.canDropFirmwareFiles()
                DragEvent.ACTION_DROP -> {
                    val uris = collectUris(event.clipData)
                    if (!NativeBridge.canDropFirmwareFiles() || uris.isEmpty()) {
                        false
                    } else {
                        val grant = requestDragAndDropPermissions(event)
                        selectUpdateFiles(uris) { grant?.release() }
                        true
                    }
                }
                else -> true
            }
        }
        appearance.attach(saved.theme)
    }

    // singleTop: a shortcut tap while running lands here.
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        shortcutDestination(intent)?.let(NativeBridge::openDestination)
    }

    override fun onStart() {
        super.onStart()
        if (!usbReceiverRegistered) {
            val filter =
                IntentFilter().apply {
                    addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED)
                    addAction(UsbManager.ACTION_USB_DEVICE_DETACHED)
                }
            ContextCompat.registerReceiver(this, usbReceiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
            usbReceiverRegistered = true
        }
    }

    override fun onResume() {
        super.onResume()
        if (::appearance.isInitialized) appearance.refresh()
        // System settings may have changed while backgrounded:
        // onConfigurationChanged is not guaranteed before onResume,
        // and a wallpaper-only Monet change is not one at all.
        syncLanguage()
        bluetooth.refreshBondedAddress()
        gamepad.resume()
        // Reclaim the top back-callback slot after backgrounding.
        backHandler.refresh()
        tryAutoConnectUsb()
    }

    override fun onStop() {
        if (usbReceiverRegistered) {
            unregisterReceiver(usbReceiver)
            usbReceiverRegistered = false
        }
        super.onStop()
    }

    private fun tryAutoConnectUsb() {
        if (UsbHid.consumeAutoConnectCandidate()) {
            NativeBridge.usbDeviceAttached()
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        // Focus can return without onResume (multi-window); pick up
        // the same background changes as in onResume.
        if (hasFocus && ::appearance.isInitialized) {
            appearance.refresh()
            syncLanguage()
            backHandler.refresh()
        }
    }

    override fun onPause() {
        gamepad.pause()
        super.onPause()
    }

    override fun onDestroy() {
        if (::backHandler.isInitialized) {
            backHandler.detach()
            NativeBridge.detachBackHandler(backHandler)
        }
        if (::actions.isInitialized) NativeBridge.detach(actions)
        if (::bluetooth.isInitialized) bluetooth.cancel()
        UsbHid.cancelAccess()
        super.onDestroy()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        if (::appearance.isInitialized) appearance.refresh()
        syncLanguage()
    }

    // Pushes external language changes (system picker) into the
    // running UI. Our own LocaleManager write resolves to the same
    // choice, so the diff makes its echo a no-op.
    private fun syncLanguage() {
        val choice = AppLanguage.resolve(this, UiPreferences(this))
        if (choice != NativeBridge.languageChoice) {
            NativeBridge.pushLanguageChoice(choice)
        }
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean =
        (::gamepad.isInitialized && gamepad.onMotion(event)) || super.dispatchGenericMotionEvent(event)

    override fun dispatchKeyEvent(event: KeyEvent): Boolean =
        (::gamepad.isInitialized && gamepad.onKey(event)) || super.dispatchKeyEvent(event)

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        bluetooth.permissionsReturned(requestCode, grantResults)
    }

    @Deprecated("NativeActivity receives results through the platform callback")
    @Suppress("DEPRECATION")
    override fun onActivityResult(
        requestCode: Int,
        resultCode: Int,
        data: Intent?,
    ) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == PlatformActions.REQUEST_PICK_FIRMWARE) {
            if (resultCode == RESULT_OK) {
                selectUpdateFiles(collectUris(data?.clipData).ifEmpty { listOfNotNull(data?.data) })
            }
            return
        }
        if (requestCode == PlatformActions.REQUEST_PICK_FLASHLOADER_MULTI) {
            if (resultCode == RESULT_OK && data != null) {
                val uris = collectUris(data.clipData).ifEmpty { listOfNotNull(data.data) }
                if (uris.isNotEmpty()) {
                    Thread {
                        for (uri in uris) {
                            val (name, bytes) = readPickedUri(uri)
                            NativeBridge.flashloaderFilePicked(-1, name, bytes)
                        }
                    }.start()
                }
            }
            return
        }
        if (requestCode in PlatformActions.REQUEST_PICK_FLASHLOADER_SLOT_BASE..(PlatformActions.REQUEST_PICK_FLASHLOADER_SLOT_BASE + 2)) {
            if (resultCode == RESULT_OK) {
                val slot = requestCode - PlatformActions.REQUEST_PICK_FLASHLOADER_SLOT_BASE
                data?.data?.let { uri ->
                    Thread {
                        val (name, bytes) = readPickedUri(uri)
                        NativeBridge.flashloaderFilePicked(slot, name, bytes)
                    }.start()
                }
            }
            return
        }
        bluetooth.activityResult(requestCode)
    }

    private fun collectUris(clip: ClipData?): List<Uri> =
        (0 until (clip?.itemCount ?: 0)).mapNotNull { clip?.getItemAt(it)?.uri }

    private fun selectUpdateFiles(uris: List<Uri>, onDone: () -> Unit = {}) {
        Thread {
            try {
                val files = uris.distinct().take(16).map(::readPickedUri)
                NativeBridge.firmwareFilesPicked(
                    files.map { it.first }.toTypedArray(),
                    files.map { it.second }.toTypedArray(),
                )
            } finally {
                onDone()
            }
        }.start()
    }

    private fun readPickedUri(uri: Uri): Pair<String, ByteArray> {
        val name =
            try {
                contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                    if (cursor.moveToFirst()) cursor.getString(0) else null
                }
            } catch (_: RuntimeException) {
                null
            } ?: uri.lastPathSegment ?: "firmware.bin"
        val bytes =
            try {
                contentResolver.openInputStream(uri)?.use { input ->
                    val maxBytes = 4 * 1024 * 1024
                    val buffer = ByteArray(16 * 1024)
                    val out = java.io.ByteArrayOutputStream()
                    while (true) {
                        val read = input.read(buffer)
                        if (read <= 0) break
                        if (out.size() + read > maxBytes) {
                            return@use ByteArray(0)
                        }
                        out.write(buffer, 0, read)
                    }
                    out.toByteArray()
                }
            } catch (_: Exception) {
                null
            } ?: ByteArray(0)
        return name to bytes
    }

    private fun shortcutDestination(intent: Intent?): Int? =
        when (intent?.getStringExtra(EXTRA_DESTINATION)) {
            "log" -> 0
            "settings" -> 1
            "test" -> 2
            else -> null
        }

    private companion object {
        const val EXTRA_DESTINATION = "dev.stadia.hidconfig.extra.DESTINATION"

        init {
            System.loadLibrary("stadia_hid_config_android")
        }
    }
}

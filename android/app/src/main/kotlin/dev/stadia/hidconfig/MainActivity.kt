package dev.stadia.hidconfig

import android.app.NativeActivity
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.KeyEvent
import android.view.MotionEvent
import dev.stadia.hidconfig.appearance.WindowAppearance
import dev.stadia.hidconfig.bluetooth.BluetoothController
import dev.stadia.hidconfig.input.GamepadInput
import dev.stadia.hidconfig.platform.BackHandler
import dev.stadia.hidconfig.platform.NativeBridge
import dev.stadia.hidconfig.platform.PlatformActions
import dev.stadia.hidconfig.settings.AppLanguage
import dev.stadia.hidconfig.settings.UiPreferences

class MainActivity : NativeActivity() {
    private lateinit var appearance: WindowAppearance
    private lateinit var bluetooth: BluetoothController
    private lateinit var gamepad: GamepadInput
    private lateinit var actions: PlatformActions
    private lateinit var backHandler: BackHandler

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
                NativeBridge::safeArea,
                NativeBridge::setSystemDark,
                NativeBridge::setSystemAccents,
                NativeBridge::setFontScale,
            )
        bluetooth = BluetoothController(this, NativeBridge::setBleAddress)
        gamepad = GamepadInput(this, NativeBridge::gamepad)
        actions = PlatformActions(this, preferences, appearance, bluetooth)
        UsbHid.init(applicationContext)
        NativeBridge.attach(actions, UsbHid::class.java)
        appearance.attach(saved.theme)
    }

    // singleTop: a shortcut tap while running lands here.
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        shortcutDestination(intent)?.let(NativeBridge::openDestination)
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
        if (::appearance.isInitialized) appearance.detach()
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
                val uri = data?.data
                if (uri != null) {
                    handlePickedFirmware(uri)
                }
            }
            return
        }
        bluetooth.activityResult(requestCode)
    }

    private fun handlePickedFirmware(uri: android.net.Uri) {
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
        NativeBridge.firmwareFilePicked(name, bytes)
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
    }
}

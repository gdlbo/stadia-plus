package dev.stadia.hidconfig

import android.app.NativeActivity
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.view.KeyEvent
import android.view.MotionEvent
import dev.stadia.hidconfig.appearance.WindowAppearance
import dev.stadia.hidconfig.bluetooth.BluetoothController
import dev.stadia.hidconfig.input.GamepadInput
import dev.stadia.hidconfig.platform.NativeBridge
import dev.stadia.hidconfig.platform.PlatformActions
import dev.stadia.hidconfig.platform.PredictiveBack
import dev.stadia.hidconfig.settings.AppLanguage
import dev.stadia.hidconfig.settings.UiPreferences

/** Adapts Android lifecycle and input events to the native Slint application. */
class MainActivity : NativeActivity() {
    private lateinit var appearance: WindowAppearance
    private lateinit var bluetooth: BluetoothController
    private lateinit var gamepad: GamepadInput
    private lateinit var actions: PlatformActions
    private lateinit var predictiveBack: PredictiveBack

    override fun onCreate(savedInstanceState: Bundle?) {
        // Resolve and push preferences/language before super.onCreate
        // starts the native thread: android_main reads them at startup,
        // and on recreation (per-app language change) the statics still
        // hold the previous choice, so pushing afterwards would race
        // the new UI. The bridge setters only store values in the
        // already-loadable native library; attach() still runs below.
        val preferences = UiPreferences(this)
        val language = AppLanguage.resolveAtStartup(this, preferences)
        val saved = preferences.read().copy(language = language)
        NativeBridge.preferences(saved)
        NativeBridge.setSystemLanguage(AppLanguage.systemLanguage(this))
        // App-shortcut destination (res/xml/shortcuts.xml). Only on a
        // fresh create: recreation (language change, process restore)
        // redelivers the original intent, and the restored UI state
        // must win over re-opening the shortcut screen.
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
        predictiveBack = PredictiveBack(this)
        NativeBridge.attach(actions, UsbHid::class.java)
        NativeBridge.attachPredictiveBack(predictiveBack)
        appearance.attach(saved.theme)
    }

    // singleTop: a shortcut tap while the app is already running
    // lands here instead of stacking a second NativeActivity.
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        shortcutDestination(intent)?.let(NativeBridge::openDestination)
    }

    override fun onResume() {
        super.onResume()
        appearance.refresh()
        bluetooth.refreshBondedAddress()
        gamepad.resume()
    }

    override fun onPause() {
        gamepad.pause()
        super.onPause()
    }

    override fun onDestroy() {
        predictiveBack.detach()
        NativeBridge.detachPredictiveBack(predictiveBack)
        NativeBridge.detach(actions)
        bluetooth.cancel()
        UsbHid.cancelAccess()
        appearance.detach()
        super.onDestroy()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        appearance.refresh()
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
        bluetooth.activityResult(requestCode)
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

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
        // Push preferences/language before super.onCreate starts the
        // native thread: android_main reads them at startup, and the
        // bridge setters only store values until attach() below.
        val preferences = UiPreferences(this)
        val language = AppLanguage.resolveAtStartup(this, preferences)
        val saved = preferences.read().copy(language = language)
        NativeBridge.preferences(saved)
        NativeBridge.pushSystemLanguage(AppLanguage.systemLanguage(this))
        // Attach before the native thread starts, so Rust's first
        // can-go-back push cannot land with nothing attached.
        predictiveBack = PredictiveBack(this)
        NativeBridge.attachPredictiveBack(predictiveBack)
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
        predictiveBack.refresh()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        // Focus can return without onResume (multi-window); pick up
        // the same background changes as in onResume.
        if (hasFocus && ::appearance.isInitialized) {
            appearance.refresh()
            syncLanguage()
        }
    }

    override fun onPause() {
        gamepad.pause()
        super.onPause()
    }

    override fun onDestroy() {
        if (::predictiveBack.isInitialized) {
            predictiveBack.detach()
            NativeBridge.detachPredictiveBack(predictiveBack)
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

    /**
     * Pushes external language changes (system picker, or device
     * language under Auto) into the running UI. Our own LocaleManager
     * write echoes [NativeBridge.languageChoice] and is ignored;
     * pushes are diffed, so repeat calls are no-ops.
     */
    private fun syncLanguage() {
        val preferences = UiPreferences(this)
        val choice = AppLanguage.resolveAtStartup(this, preferences)
        val systemLanguage = AppLanguage.systemLanguage(this)
        val systemChanged = systemLanguage != NativeBridge.systemLanguagePushed
        if (systemChanged) NativeBridge.pushSystemLanguage(systemLanguage)
        if (choice != NativeBridge.languageChoice ||
            (systemChanged && choice == AppLanguage.AUTO)
        ) {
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

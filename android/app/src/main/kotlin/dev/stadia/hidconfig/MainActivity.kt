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
        NativeBridge.pushSystemLanguage(AppLanguage.systemLanguage(this))
        // Attach predictive back before super.onCreate starts the
        // native thread, so the first can-go-back push from Rust
        // cannot land while no PredictiveBack is attached yet.
        predictiveBack = PredictiveBack(this)
        NativeBridge.attachPredictiveBack(predictiveBack)
        // App-shortcut destination (res/xml/shortcuts.xml). Only on a
        // fresh create: recreation (process restore) redelivers the
        // original intent, and the restored UI state must win over
        // re-opening the shortcut screen.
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

    // singleTop: a shortcut tap while the app is already running
    // lands here instead of stacking a second NativeActivity.
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        shortcutDestination(intent)?.let(NativeBridge::openDestination)
    }

    override fun onResume() {
        super.onResume()
        if (::appearance.isInitialized) appearance.refresh()
        // Language/theme/font/Monet may have changed in system
        // Settings while we were backgrounded. onConfigurationChanged
        // is not guaranteed to be delivered to a stopped activity
        // before onResume (and a wallpaper-only Monet change is not a
        // configuration change at all), so re-read everything here:
        // appearance.refresh() above covers night mode, accents, font
        // scale and insets; this covers the language choice.
        syncLanguage()
        bluetooth.refreshBondedAddress()
        gamepad.resume()
        // Reclaim the top back-callback slot in case the window or
        // Slint's helper was rebuilt while we were backgrounded.
        predictiveBack.refresh()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        // Multi-window / picture-in-picture style returns regain focus
        // without onResume; the same background changes as above must
        // still be picked up instead of leaving stale theme/language.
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
     * Locale is in configChanges, so per-app language writes (ours
     * after an in-app pick, or the system Settings picker) arrive
     * here instead of recreating the NativeActivity. Our own write
     * echoes the choice the native UI already applied; anything else
     * is an external change and is pushed into the running UI live.
     * The same applies to a device-language change under Auto.
     * Also called from onResume/onWindowFocusChanged, where it is a
     * no-op unless the choice changed while backgrounded: the pushes
     * below are diffed against what Rust was last told.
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

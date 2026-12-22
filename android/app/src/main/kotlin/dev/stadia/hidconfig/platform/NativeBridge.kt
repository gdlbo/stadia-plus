package dev.stadia.hidconfig.platform

import dev.stadia.hidconfig.appearance.SafeArea
import dev.stadia.hidconfig.bluetooth.BluetoothStatus
import dev.stadia.hidconfig.input.GamepadState
import dev.stadia.hidconfig.settings.SavedUiPreferences
import java.lang.ref.WeakReference
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.util.Locale

/** Static entry points and JVM descriptors are shared with the Rust cdylib. */
internal object NativeBridge {
    init {
        System.loadLibrary("stadia_hid_config_android")
    }

    @Volatile
    private var activityActions = WeakReference<PlatformActions>(null)

    @Volatile
    private var predictiveBack = WeakReference<PredictiveBack>(null)

    private val actions: PlatformActions?
        get() = activityActions.get()

    private val timestampFormat = DateTimeFormatter.ofPattern("HH:mm:ss", Locale.ROOT)

    fun attach(
        actions: PlatformActions,
        usbClass: Class<*>,
    ) {
        initJavaBridge(usbClass)
        activityActions = WeakReference(actions)
    }

    fun detach(actions: PlatformActions) {
        if (this.actions === actions) activityActions.clear()
    }

    fun attachPredictiveBack(back: PredictiveBack) {
        predictiveBack = WeakReference(back)
    }

    fun detachPredictiveBack(back: PredictiveBack) {
        if (predictiveBack.get() === back) predictiveBack.clear()
    }

    /** Called from Rust when Back gains/loses an in-app destination. */
    @JvmStatic
    fun setBackEnabled(enabled: Int) {
        predictiveBack.get()?.setEnabled(enabled != 0)
    }

    fun preferences(value: SavedUiPreferences) = setSavedPrefs(value.theme, value.accent, value.language)

    fun safeArea(value: SafeArea) = setSystemInsets(value.left, value.top, value.right, value.bottom)

    fun gamepad(value: GamepadState) =
        updateGamepad(
            value.leftX,
            value.leftY,
            value.rightX,
            value.rightY,
            value.leftTrigger,
            value.rightTrigger,
            value.buttons,
            value.connected,
            value.intervalMs,
            value.ageMs,
            value.estimateMs,
        )

    @JvmStatic
    fun blePreflight(): String = (actions?.bluetooth?.preflight() ?: BluetoothStatus.UNAVAILABLE).nativeCode

    @JvmStatic
    fun requestBluetoothAccess(): String = (actions?.bluetooth?.requestAccess() ?: BluetoothStatus.UNAVAILABLE).nativeCode

    @JvmStatic
    fun savePref(
        key: String,
        value: Int,
    ) {
        actions?.savePreference(key, value)
    }

    @JvmStatic
    fun haptic(kind: Int) {
        actions?.haptic(kind)
    }

    @JvmStatic
    fun copyText(text: String) {
        actions?.copyText(text)
    }

    @JvmStatic
    fun shareLog(text: String) {
        actions?.shareLog(text)
    }

    @JvmStatic
    fun openUrl(url: String) {
        actions?.openUrl(url)
    }

    @JvmStatic
    fun timestamp(): String = LocalTime.now().format(timestampFormat)

    /**
     * Predictive-back gesture event for Rust: kind 0 = started,
     * 1 = progressed, 2 = cancelled, 3 = invoked (commit);
     * progress 0..1; edge 0 = left, 1 = right, 2 = button.
     */
    @JvmStatic
    external fun backGesture(kind: Int, progress: Float, edge: Int)

    /**
     * App-shortcut destination: 0 = activity log, 1 = settings,
     * 2 = test page. Rust queues it and applies it on the UI timer,
     * so it works both before android_main starts and while running.
     */
    @JvmStatic
    external fun openDestination(destination: Int)

    @JvmStatic
    external fun setBleAddress(address: String)

    @JvmStatic
    external fun setSystemLanguage(language: String)

    @JvmStatic
    external fun setSystemDark(dark: Boolean)

    @JvmStatic
    external fun setSystemAccents(colors: IntArray)

    @JvmStatic
    external fun setFontScale(scale: Float)

    @JvmStatic
    private external fun initJavaBridge(usbClass: Class<*>)

    @JvmStatic
    private external fun setSystemInsets(
        left: Float,
        top: Float,
        right: Float,
        bottom: Float,
    )

    @JvmStatic
    private external fun setSavedPrefs(
        theme: Int,
        accent: Int,
        language: Int,
    )

    @JvmStatic
    private external fun updateGamepad(
        leftX: Float,
        leftY: Float,
        rightX: Float,
        rightY: Float,
        leftTrigger: Float,
        rightTrigger: Float,
        buttons: Long,
        connected: Boolean,
        intervalMs: Float,
        ageMs: Float,
        estimateMs: Float,
    )
}

package dev.stadia.hidconfig.platform

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.util.Log
import android.view.HapticFeedbackConstants
import dev.stadia.hidconfig.R
import dev.stadia.hidconfig.appearance.WindowAppearance
import dev.stadia.hidconfig.bluetooth.BluetoothController
import dev.stadia.hidconfig.settings.AppLanguage
import dev.stadia.hidconfig.settings.UiPreferences

/** Routes JNI calls that require an Activity to the Android main thread. */
internal class PlatformActions(
    private val activity: Activity,
    private val preferences: UiPreferences,
    private val appearance: WindowAppearance,
    val bluetooth: BluetoothController,
) {
    fun savePreference(
        key: String,
        value: Int,
    ) {
        if (key == "lang") {
            if (value !in AppLanguage.AUTO..AppLanguage.CHINESE) return
            // Mirror first (committed), then write the system per-app
            // language on Android 13+. Locale is in configChanges, so
            // that write arrives as onConfigurationChanged instead of
            // recreating the activity; MainActivity recognises the
            // echo (NativeBridge.languageChoice) and does not push it
            // back into the native UI. Below Android 13 the preference
            // is the only store and the sync marker stays untouched,
            // so an OS upgrade still migrates this choice.
            val synced = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) true else null
            preferences.saveLanguage(value, synced)
            onMainThread("apply app language") { AppLanguage.applyChoice(activity, value) }
            return
        }
        preferences.save(key, value)
        if (key == "theme" && value in 0..2) {
            onMainThread("change system bar appearance") { appearance.setThemeMode(value) }
        }
    }

    @Volatile
    private var lastTickMs = 0L

    /**
     * Semantic haptics, mirroring Compose M3: 0 tick, 1 confirm,
     * 2 segment switch, 3 toggle on, 4 toggle off, 5 reject,
     * 6 gesture threshold. Tick-like kinds are throttled so a fast
     * slider drag cannot queue a buzz per value.
     */
    // Constants are inlined ints and every newer one is SDK-guarded
    // above its fallback, so referencing them is safe on minSdk 26.
    @SuppressLint("InlinedApi")
    fun haptic(kind: Int) {
        val api = Build.VERSION.SDK_INT
        val feedback =
            when {
                kind == 1 && api >= Build.VERSION_CODES.R -> HapticFeedbackConstants.CONFIRM
                kind == 1 -> HapticFeedbackConstants.KEYBOARD_TAP
                kind == 2 && api >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE -> HapticFeedbackConstants.SEGMENT_TICK
                kind == 3 && api >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE -> HapticFeedbackConstants.TOGGLE_ON
                kind == 4 && api >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE -> HapticFeedbackConstants.TOGGLE_OFF
                kind == 5 && api >= Build.VERSION_CODES.R -> HapticFeedbackConstants.REJECT
                kind == 5 -> HapticFeedbackConstants.LONG_PRESS
                kind == 6 && api >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE ->
                    HapticFeedbackConstants.GESTURE_THRESHOLD_ACTIVATE
                kind == 6 && api >= Build.VERSION_CODES.R -> HapticFeedbackConstants.GESTURE_START
                else -> HapticFeedbackConstants.CLOCK_TICK
            }
        if (kind == 0 || kind == 2) {
            val now = android.os.SystemClock.uptimeMillis()
            if (now - lastTickMs < 40) return
            lastTickMs = now
        }
        onMainThread("play haptic feedback") { activity.window.decorView.performHapticFeedback(feedback) }
    }

    fun copyText(text: String) {
        onMainThread("copy activity log") {
            activity
                .getSystemService(ClipboardManager::class.java)
                ?.setPrimaryClip(ClipData.newPlainText("Stadia Plus log", text))
        }
    }

    fun shareLog(text: String) {
        onMainThread("share activity log") {
            val send =
                Intent(Intent.ACTION_SEND).apply {
                    type = "text/plain"
                    putExtra(Intent.EXTRA_TEXT, text)
                }
            activity.startActivity(Intent.createChooser(send, activity.getString(R.string.share_log)))
        }
    }

    fun openUrl(url: String) {
        val uri = Uri.parse(url)
        if (uri.scheme != "https" && uri.scheme != "http") return
        onMainThread("open web page") {
            activity.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE))
        }
    }

    private fun onMainThread(
        description: String,
        effect: () -> Unit,
    ) {
        activity.runOnUiThread {
            if (activity.isFinishing || activity.isDestroyed) return@runOnUiThread
            try {
                effect()
            } catch (error: RuntimeException) {
                Log.w("StadiaPlatform", "Cannot $description", error)
            }
        }
    }
}

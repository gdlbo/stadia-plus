package dev.stadia.hidconfig.platform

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
        preferences.save(key, value)
        if (key == "theme" && value in 0..2) {
            onMainThread("change system bar appearance") { appearance.setThemeMode(value) }
        }
    }

    fun haptic(kind: Int) {
        val feedback =
            when {
                kind == 1 && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R -> HapticFeedbackConstants.CONFIRM
                kind == 1 -> HapticFeedbackConstants.KEYBOARD_TAP
                kind == 2 && Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE -> HapticFeedbackConstants.SEGMENT_TICK
                else -> HapticFeedbackConstants.CLOCK_TICK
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

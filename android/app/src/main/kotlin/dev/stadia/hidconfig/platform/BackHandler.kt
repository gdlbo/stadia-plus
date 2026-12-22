package dev.stadia.hidconfig.platform

import android.annotation.TargetApi
import android.app.Activity
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import java.lang.ref.WeakReference

/**
 * Routes Back to the Slint UI while it has an in-app destination
 * (sheet, log, non-root tab); at the root nothing is registered, so
 * Back exits the app. Below Android 13 the UI receives Key.Back
 * instead and this class stays inert.
 *
 * PRIORITY_OVERLAY, not PRIORITY_DEFAULT: Slint's helper registers
 * its own plain callback at PRIORITY_DEFAULT and never unregisters
 * it, and within a priority the newest registration wins, which
 * would shadow this callback whenever the helper (re)registers
 * after us. OVERLAY wins regardless of registration order.
 */
internal class BackHandler(activity: Activity) {
    private val activityRef = WeakReference(activity)
    private val mainHandler = Handler(Looper.getMainLooper())

    @Volatile
    private var wanted = false

    @Volatile
    private var detached = false
    private var registered = false
    private var callback: OnBackInvokedCallback? = null

    /** Called from native code (any thread) when UI back state changes. */
    fun setEnabled(enabled: Boolean) {
        if (detached) return
        wanted = enabled
        runOnMain { apply() }
    }

    // Re-registers on resume/focus in case the window/helper stack
    // was rebuilt while backgrounded.
    fun refresh() {
        if (detached) return
        runOnMain {
            if (wanted && registered) {
                unregister()
            }
            apply()
        }
    }

    fun detach() {
        detached = true
        wanted = false
        runOnMain { apply() }
    }

    private fun runOnMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            block()
        } else {
            mainHandler.post(block)
        }
    }

    private fun unregister() {
        val activity = activityRef.get() ?: return
        if (Build.VERSION.SDK_INT < 33) return
        callback?.let { activity.onBackInvokedDispatcher.unregisterOnBackInvokedCallback(it) }
        registered = false
    }

    private fun apply() {
        val activity = activityRef.get() ?: return
        if (Build.VERSION.SDK_INT < 33) return
        if (wanted == registered) return
        if (wanted) {
            if (activity.isFinishing || activity.isDestroyed) return
            val cb = callback ?: createCallback().also { callback = it }
            activity.onBackInvokedDispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_OVERLAY,
                cb,
            )
            registered = true
        } else {
            unregister()
        }
    }

    // Only called behind apply()'s SDK_INT >= 33 guard; the
    // annotation satisfies lint's NewApi check.
    @TargetApi(Build.VERSION_CODES.TIRAMISU)
    private fun createCallback(): OnBackInvokedCallback =
        OnBackInvokedCallback { NativeBridge.backPressed() }
}

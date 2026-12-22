package dev.stadia.hidconfig.platform

import android.annotation.TargetApi
import android.app.Activity
import android.os.Build
import android.os.Handler
import android.util.Log
import android.os.Looper
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import java.lang.ref.WeakReference

/**
 * Bridges Android predictive back to the Slint UI. Registered only
 * while Back has an in-app destination; at the root nothing is
 * registered, so the system keeps its back-to-home animation.
 *
 * PRIORITY_OVERLAY, not PRIORITY_DEFAULT: Slint's helper registers
 * its own plain callback at PRIORITY_DEFAULT and never unregisters
 * it, and within a priority the newest registration wins, which
 * would shadow this callback whenever the helper (re)registers
 * after us. OVERLAY wins regardless of registration order.
 *
 * Events go to native code as (kind, progress, edge) — see
 * [NativeBridge.backGesture]. API 34+ gets progress, API 33 only
 * the plain invoked callback, below that Slint gets Key.Back.
 */
internal class PredictiveBack(activity: Activity) {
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
    // was rebuilt while backgrounded. Unregister first: registering
    // the same instance again is defined to replace the old entry,
    // but doing it explicitly keeps `registered` truthful.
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

    // Registration must land before the next gesture starts; a
    // posted apply can sit behind lifecycle work on the main queue.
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
        Log.i(TAG, "predictive back callback unregistered")
    }

    private fun apply() {
        val activity = activityRef.get() ?: return
        if (Build.VERSION.SDK_INT < 33) return
        if (wanted == registered) return
        val dispatcher = activity.onBackInvokedDispatcher
        if (wanted) {
            if (activity.isFinishing || activity.isDestroyed) return
            val cb = callback ?: createCallback().also { callback = it }
            dispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_OVERLAY,
                cb,
            )
            registered = true
            Log.i(TAG, "predictive back callback registered")
        } else {
            unregister()
        }
    }

    // Only called behind apply()'s SDK_INT >= 33 guard; the
    // annotation satisfies lint's NewApi check.
    @TargetApi(Build.VERSION_CODES.TIRAMISU)
    private fun createCallback(): OnBackInvokedCallback =
        if (Build.VERSION.SDK_INT >= 34) {
            PredictiveBackAnimationCallback()
        } else {
            OnBackInvokedCallback {
                NativeBridge.backGesture(KIND_INVOKED, 1f, EDGE_BUTTON)
            }
        }

    internal companion object {
        const val TAG = "StadiaBack"
        const val KIND_STARTED = 0
        const val KIND_PROGRESSED = 1
        const val KIND_CANCELLED = 2
        const val KIND_INVOKED = 3
        const val EDGE_BUTTON = 2
    }
}

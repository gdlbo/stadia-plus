package dev.stadia.hidconfig.platform

import android.annotation.TargetApi
import android.app.Activity
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import java.lang.ref.WeakReference

/**
 * Bridges Android predictive back to the Slint UI.
 *
 * The callback is registered only while Back has somewhere to go inside
 * the app (a sheet/dialog/log overlay is open, or a non-root tab is
 * showing); the Rust side toggles that through [setEnabled] as UI state
 * changes. At the root nothing is registered by us, so the system keeps
 * its own back-to-home predictive animation.
 *
 * Registration uses [OnBackInvokedDispatcher.PRIORITY_OVERLAY], not
 * PRIORITY_DEFAULT. Slint's Android backend (SlintAndroidJavaHelper,
 * 1.18+) registers its own plain OnBackInvokedCallback at
 * PRIORITY_DEFAULT from the helper constructor and never unregisters
 * it; a new helper is created per window/activity instance. Within one
 * priority the most recently registered callback wins, so at
 * PRIORITY_DEFAULT our animation callback only receives the gesture
 * until Slint (re)registers after us — on hardware that made the
 * predictive preview never appear, with Back falling through to
 * Slint's plain callback (Key.Back, no progress). OVERLAY is the
 * documented priority for menus/drawers/sheets that must receive Back
 * before non-overlays, and it wins regardless of registration order.
 * While disabled we unregister entirely, handing Back back to
 * Slint/system at the root.
 *
 * Gesture events are forwarded to native code as (kind, progress, edge):
 * kind 0 = started, 1 = progressed, 2 = cancelled, 3 = invoked (commit);
 * progress is 0..1; edge follows BackEvent (0 = left, 1 = right,
 * 2 = button). The UI slides/fades the topmost layer with progress,
 * rolls it back on cancel, and closes it on commit.
 *
 * API 34+ gets the full animation callback. API 33 has only the plain
 * invoked callback, so Back still closes overlays there, just without
 * progress. Below that, Slint receives the legacy Key.Back event.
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
        mainHandler.post { apply() }
    }

    /**
     * Re-registers the callback (moving it back to the top of its
     * priority) when it should be active. Called on resume, in case
     * the window/helper stack was rebuilt while we were backgrounded.
     */
    fun refresh() {
        if (detached) return
        mainHandler.post {
            if (wanted && registered) {
                // Re-registering the same instance removes and re-adds
                // it, which puts it back on top within its priority.
                registered = false
            }
            apply()
        }
    }

    fun detach() {
        detached = true
        wanted = false
        mainHandler.post { apply() }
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
            Log.i(TAG, "predictive back callback registered (PRIORITY_OVERLAY)")
        } else {
            callback?.let { dispatcher.unregisterOnBackInvokedCallback(it) }
            registered = false
            Log.i(TAG, "predictive back callback unregistered")
        }
    }

    // Only called from apply() after its SDK_INT >= 33 guard; the
    // annotation keeps lint's NewApi check from flagging the API 33
    // callback type and the API 34 animation callback below.
    @TargetApi(Build.VERSION_CODES.TIRAMISU)
    private fun createCallback(): OnBackInvokedCallback =
        if (Build.VERSION.SDK_INT >= 34) {
            PredictiveBackAnimationCallback()
        } else {
            OnBackInvokedCallback {
                Log.i(TAG, "back invoked (API 33 plain callback)")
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

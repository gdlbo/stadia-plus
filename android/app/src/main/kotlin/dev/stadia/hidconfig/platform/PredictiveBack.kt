package dev.stadia.hidconfig.platform

import android.app.Activity
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.window.BackEvent
import android.window.OnBackAnimationCallback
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
 * Gesture events are forwarded to native code as (kind, progress, edge):
 * kind 0 = started, 1 = progressed, 2 = cancelled, 3 = invoked (commit);
 * progress is 0..1; edge follows [BackEvent] (0 = left, 1 = right,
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
    private var registered = false
    private var callback: OnBackInvokedCallback? = null

    /** Called from native code (any thread) when UI back state changes. */
    fun setEnabled(enabled: Boolean) {
        wanted = enabled
        mainHandler.post { apply() }
    }

    fun detach() {
        wanted = false
        mainHandler.post { apply() }
    }

    private fun apply() {
        val activity = activityRef.get() ?: return
        if (Build.VERSION.SDK_INT < 33) return
        if (wanted == registered) return
        val dispatcher = activity.onBackInvokedDispatcher
        if (wanted) {
            val cb = callback ?: createCallback().also { callback = it }
            // PRIORITY_DEFAULT: Slint 1.18+ registers its own callback at
            // the same priority during init; within one priority the most
            // recently registered callback wins, and ours is registered
            // later (driven by UI state), so it takes precedence while
            // enabled and hands Back back to Slint/system when disabled.
            dispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                cb,
            )
            registered = true
        } else {
            callback?.let { dispatcher.unregisterOnBackInvokedCallback(it) }
            registered = false
        }
    }

    private fun createCallback(): OnBackInvokedCallback =
        if (Build.VERSION.SDK_INT >= 34) {
            AnimationCallback()
        } else {
            OnBackInvokedCallback { NativeBridge.backGesture(KIND_INVOKED, 1f, EDGE_BUTTON) }
        }

    // Only instantiated on API 34+; kept as a separate class so older
    // runtimes never load the API 34 types.
    private inner class AnimationCallback : OnBackAnimationCallback {
        override fun onBackStarted(backEvent: BackEvent) {
            NativeBridge.backGesture(KIND_STARTED, backEvent.progress, backEvent.swipeEdge)
        }

        override fun onBackProgressed(backEvent: BackEvent) {
            NativeBridge.backGesture(KIND_PROGRESSED, backEvent.progress, backEvent.swipeEdge)
        }

        override fun onBackCancelled() {
            NativeBridge.backGesture(KIND_CANCELLED, 0f, EDGE_BUTTON)
        }

        override fun onBackInvoked() {
            NativeBridge.backGesture(KIND_INVOKED, 1f, EDGE_BUTTON)
        }
    }

    private companion object {
        const val KIND_STARTED = 0
        const val KIND_PROGRESSED = 1
        const val KIND_CANCELLED = 2
        const val KIND_INVOKED = 3
        const val EDGE_BUTTON = 2
    }
}

package dev.stadia.hidconfig.platform

import android.annotation.TargetApi
import android.os.Build
import android.util.Log
import android.window.BackEvent
import android.window.OnBackAnimationCallback

/**
 * Predictive-back animation callback, API 34+ only.
 *
 * Kept in its own file/class so runtimes below API 34 never load the
 * API 34 types; [PredictiveBack] instantiates it only behind an
 * SDK_INT >= 34 guard.
 */
@TargetApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
internal class PredictiveBackAnimationCallback : OnBackAnimationCallback {
    override fun onBackStarted(backEvent: BackEvent) {
        Log.i(PredictiveBack.TAG, "back gesture started (edge=${backEvent.swipeEdge})")
        NativeBridge.backGesture(PredictiveBack.KIND_STARTED, backEvent.progress, backEvent.swipeEdge)
    }

    override fun onBackProgressed(backEvent: BackEvent) {
        NativeBridge.backGesture(PredictiveBack.KIND_PROGRESSED, backEvent.progress, backEvent.swipeEdge)
    }

    override fun onBackCancelled() {
        Log.i(PredictiveBack.TAG, "back gesture cancelled")
        NativeBridge.backGesture(PredictiveBack.KIND_CANCELLED, 0f, PredictiveBack.EDGE_BUTTON)
    }

    override fun onBackInvoked() {
        Log.i(PredictiveBack.TAG, "back invoked (commit)")
        NativeBridge.backGesture(PredictiveBack.KIND_INVOKED, 1f, PredictiveBack.EDGE_BUTTON)
    }
}

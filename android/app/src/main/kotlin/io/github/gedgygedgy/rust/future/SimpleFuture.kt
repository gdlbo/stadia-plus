package io.github.gedgygedgy.rust.future

import io.github.gedgygedgy.rust.task.PollResult
import io.github.gedgygedgy.rust.task.Waker

/** A future that can be completed with a value or an exception. */
open class SimpleFuture<T> : Future<T> {
    private var waker: Waker? = null
    private var result: PollResult<T>? = null
    private var cancelled = false
    private val lock = Any()

    override fun poll(waker: Waker?): PollResult<T>? {
        var result: PollResult<T>? = null
        var oldWaker: Waker? = null
        var closeIncoming = false
        synchronized(lock) {
            if (this.result != null) {
                result = this.result
                closeIncoming = true
            } else if (cancelled) {
                // Nothing will wake this future again; do not retain the waker.
                closeIncoming = true
            } else {
                oldWaker = this.waker
                this.waker = waker
            }
        }
        oldWaker?.close()
        if (closeIncoming) waker!!.close()
        return result
    }

    override fun cancel() {
        val waker: Waker?
        synchronized(lock) {
            cancelled = true
            waker = this.waker
            this.waker = null
        }
        waker?.close()
    }

    /** Whether [cancel] has been called, i.e. nothing is waiting for the result any more. */
    fun isCancelled(): Boolean = synchronized(lock) { cancelled }

    private fun wakeInternal(result: PollResult<T>) {
        val waker: Waker?
        synchronized(lock) {
            assert(this.result == null)
            this.result = result
            waker = this.waker
            this.waker = null
        }
        if (waker != null) {
            try {
                waker.wake()
            } finally {
                waker.close()
            }
        }
    }

    open fun wake(result: T?) = wakeInternal(PollResult { result })

    open fun wakeWithThrowable(result: Throwable?) = wakeInternal(PollResult { throw FutureException(result) })
}

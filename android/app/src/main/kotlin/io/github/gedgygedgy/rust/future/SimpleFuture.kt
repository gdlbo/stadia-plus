package io.github.gedgygedgy.rust.future

import io.github.gedgygedgy.rust.task.PollResult
import io.github.gedgygedgy.rust.task.Waker

/** A future that can be completed with a value or an exception. */
open class SimpleFuture<T> : Future<T> {
    private var waker: Waker? = null
    private var result: PollResult<T>? = null
    private val lock = Any()

    override fun poll(waker: Waker?): PollResult<T>? {
        var result: PollResult<T>? = null
        var oldWaker: Waker? = null
        synchronized(lock) {
            if (this.result != null) {
                result = this.result
            } else {
                oldWaker = this.waker
                this.waker = waker
            }
        }
        oldWaker?.close()
        if (result != null) waker!!.close()
        return result
    }

    private fun wakeInternal(result: PollResult<T>) {
        val waker: Waker?
        synchronized(lock) {
            assert(this.result == null)
            this.result = result
            waker = this.waker
        }
        waker?.wake()
    }

    open fun wake(result: T?) = wakeInternal(PollResult { result })

    open fun wakeWithThrowable(result: Throwable?) = wakeInternal(PollResult { throw FutureException(result) })
}

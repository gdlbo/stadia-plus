package io.github.gedgygedgy.rust.stream

import io.github.gedgygedgy.rust.task.PollResult
import io.github.gedgygedgy.rust.task.Waker
import java.util.LinkedList
import java.util.Queue

/** A stream backed by a queue and explicitly marked finished. */
open class QueueStream<T> : Stream<T> {
    private var waker: Waker? = null
    private val result: Queue<T?> = LinkedList()
    private var finished = false
    private val lock = Any()

    override fun pollNext(waker: Waker?): PollResult<StreamPoll<T>>? {
        var result: PollResult<StreamPoll<T>>? = null
        var oldWaker: Waker? = null
        synchronized(lock) {
            if (!this.result.isEmpty()) {
                // Remove under the lock: deferring it to StreamPoll.get() races
                // with add() on the Bluetooth callback thread and corrupts the queue.
                val item = this.result.remove()
                result = PollResult { StreamPoll { item } }
            } else if (finished) {
                result = PollResult { null }
            } else {
                oldWaker = this.waker
                this.waker = waker
            }
        }
        oldWaker?.close()
        if (result != null) waker!!.close()
        return result
    }

    private fun doEvent(r: Runnable) {
        val waker: Waker?
        synchronized(lock) {
            assert(!finished)
            r.run()
            waker = this.waker
        }
        waker?.wake()
    }

    open fun add(item: T?) {
        doEvent { synchronized(lock) { result.add(item) } }
    }

    open fun finish() {
        doEvent { finished = true }
    }
}

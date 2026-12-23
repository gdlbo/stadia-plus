package io.github.gedgygedgy.rust.stream

import io.github.gedgygedgy.rust.task.PollResult
import io.github.gedgygedgy.rust.task.Waker
import java.util.LinkedList
import java.util.Queue

/**
 * A stream backed by a queue and explicitly marked finished.
 *
 * The queue is bounded: the producer is never blocked, so when the consumer
 * falls behind by more than [capacity], the oldest items are dropped.
 */
open class QueueStream<T> @JvmOverloads constructor(
    private val capacity: Int = DEFAULT_CAPACITY,
) : Stream<T> {
    private var waker: Waker? = null
    private val result: Queue<T?> = LinkedList()
    private var finished = false
    private val lock = Any()

    init {
        require(capacity > 0) { "capacity must be positive" }
    }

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

    override fun cancel() {
        val waker: Waker?
        synchronized(lock) {
            waker = this.waker
            this.waker = null
        }
        waker?.close()
    }

    private fun doEvent(r: Runnable) {
        val waker: Waker?
        synchronized(lock) {
            assert(!finished)
            r.run()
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

    /** Adds an item; if the queue is full, the oldest item is dropped to make room. */
    open fun add(item: T?) {
        // doEvent already holds the lock while running this.
        doEvent {
            if (result.size >= capacity) result.remove()
            result.add(item)
        }
    }

    open fun finish() {
        doEvent { finished = true }
    }

    companion object {
        /** Number of items held for the consumer when no capacity is given. */
        const val DEFAULT_CAPACITY = 1024
    }
}

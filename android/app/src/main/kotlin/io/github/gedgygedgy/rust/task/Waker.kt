package io.github.gedgygedgy.rust.task

import io.github.gedgygedgy.rust.ops.FnRunnable
import java.io.Closeable

/** Wraps a Rust task waker. Constructed by native code. */
class Waker private constructor(
    private val wakeRunnable: FnRunnable?,
) : Closeable {
    fun wake() {
        wakeRunnable!!.run()
    }

    override fun close() {
        wakeRunnable!!.close()
    }
}

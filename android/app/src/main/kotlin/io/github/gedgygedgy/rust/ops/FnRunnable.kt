package io.github.gedgygedgy.rust.ops

import java.io.Closeable

/** A Rust closure exposed as a closeable runnable. */
interface FnRunnable :
    Runnable,
    Closeable {
    override fun run()

    override fun close()
}

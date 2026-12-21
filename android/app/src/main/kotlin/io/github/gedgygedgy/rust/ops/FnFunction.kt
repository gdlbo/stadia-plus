package io.github.gedgygedgy.rust.ops

import java.io.Closeable
import java.util.function.Function

/** A Rust closure exposed as a closeable function. */
interface FnFunction<T, R> :
    Function<T, R>,
    Closeable {
    override fun apply(t: T): R

    override fun close()
}

package io.github.gedgygedgy.rust.ops

import java.io.Closeable
import java.util.function.BiFunction

/** A Rust closure exposed as a closeable two-argument function. */
interface FnBiFunction<T, U, R> :
    BiFunction<T, U, R>,
    Closeable {
    override fun apply(
        t: T,
        u: U,
    ): R

    override fun close()
}

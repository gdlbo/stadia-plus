package io.github.gedgygedgy.rust.ops

import io.github.gedgygedgy.rust.thread.LocalThreadChecker
import java.io.Closeable

internal class FnAdapter<O, T, U, R> private constructor(
    local: Boolean,
) : Closeable {
    private val threadChecker = LocalThreadChecker(local)

    @Suppress("unused") // Accessed by Rust through JNI.
    private var data: Long = 0

    fun call(
        self: O,
        arg1: T,
        arg2: U,
    ): R {
        threadChecker.check()
        return callInternal(self, arg1, arg2)
    }

    private external fun callInternal(
        self: O,
        arg1: T,
        arg2: U,
    ): R

    override fun close() {
        threadChecker.check()
        closeInternal()
    }

    private external fun closeInternal()
}

package io.github.gedgygedgy.rust.future

import io.github.gedgygedgy.rust.task.PollResult
import io.github.gedgygedgy.rust.task.Waker

/** A Rust-pollable asynchronous result; null means pending. */
fun interface Future<T> {
    fun poll(waker: Waker?): PollResult<T>?
}

package io.github.gedgygedgy.rust.stream

import io.github.gedgygedgy.rust.task.PollResult
import io.github.gedgygedgy.rust.task.Waker

/** A Rust-pollable stream; null means pending. */
fun interface Stream<T> {
    fun pollNext(waker: Waker?): PollResult<StreamPoll<T>>?
}

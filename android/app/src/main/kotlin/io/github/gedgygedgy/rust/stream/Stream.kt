package io.github.gedgygedgy.rust.stream

import io.github.gedgygedgy.rust.task.PollResult
import io.github.gedgygedgy.rust.task.Waker

/** A Rust-pollable stream; null means pending. */
fun interface Stream<T> {
    fun pollNext(waker: Waker?): PollResult<StreamPoll<T>>?

    /**
     * Tells this stream that its consumer has been dropped and will not poll it
     * again. Rust (`jni_utils::stream::JSendStream`) calls this when dropped
     * before the stream finishes, so any stored [Waker] can be closed
     * deterministically. The default implementation does nothing;
     * [QueueStream] overrides it.
     */
    fun cancel() {}
}

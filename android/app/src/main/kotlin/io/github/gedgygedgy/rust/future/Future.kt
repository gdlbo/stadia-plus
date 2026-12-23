package io.github.gedgygedgy.rust.future

import io.github.gedgygedgy.rust.task.PollResult
import io.github.gedgygedgy.rust.task.Waker

/** A Rust-pollable asynchronous result; null means pending. */
fun interface Future<T> {
    fun poll(waker: Waker?): PollResult<T>?

    /**
     * Tells this future that its result is no longer wanted and that it will not
     * be polled again. Rust (`jni_utils::future::JSendFuture`) calls this when
     * dropped before completion, so unstarted work can be withdrawn and any
     * stored [Waker] released. The default implementation does nothing;
     * [SimpleFuture] overrides it.
     */
    fun cancel() {}
}

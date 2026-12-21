package io.github.gedgygedgy.rust.stream

/** A stream item, which may itself be null. */
fun interface StreamPoll<T> {
    fun get(): T?
}

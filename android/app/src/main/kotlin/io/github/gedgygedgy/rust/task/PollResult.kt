package io.github.gedgygedgy.rust.task

/** A completed poll result, whose value can be null. */
fun interface PollResult<T> {
    fun get(): T?
}

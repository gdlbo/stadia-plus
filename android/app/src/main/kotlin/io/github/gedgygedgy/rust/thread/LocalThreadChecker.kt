package io.github.gedgygedgy.rust.thread

open class LocalThreadChecker(
    local: Boolean,
) {
    private val origin: Thread? = if (local) Thread.currentThread() else null

    open fun check() {
        if (origin != null && origin !== Thread.currentThread()) {
            throw LocalThreadException()
        }
    }
}

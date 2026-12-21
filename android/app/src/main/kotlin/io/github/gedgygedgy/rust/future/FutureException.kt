package io.github.gedgygedgy.rust.future

/** Carries a future's exception as its cause across the JNI boundary. */
open class FutureException(
    cause: Throwable?,
) : RuntimeException(cause)

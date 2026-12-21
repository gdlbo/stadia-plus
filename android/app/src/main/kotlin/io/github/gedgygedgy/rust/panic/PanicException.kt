package io.github.gedgygedgy.rust.panic

/** Carries a Rust panic across the JNI boundary. */
class PanicException private constructor(
    message: String?,
) : RuntimeException(message) {
    @Suppress("unused") // Accessed by Rust through JNI.
    private var any: Long = 0
}

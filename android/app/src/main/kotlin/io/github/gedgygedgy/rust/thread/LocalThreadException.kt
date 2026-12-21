package io.github.gedgygedgy.rust.thread

/** Thrown when a non-Send Rust object is accessed outside its origin thread. */
open class LocalThreadException : IllegalStateException()

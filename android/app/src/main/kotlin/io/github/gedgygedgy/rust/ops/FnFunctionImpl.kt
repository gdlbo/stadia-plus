package io.github.gedgygedgy.rust.ops

internal class FnFunctionImpl<T, R> private constructor(
    private val adapter: FnAdapter<FnFunctionImpl<T, R>, T, Void?, R>,
) : FnFunction<T, R> {
    override fun apply(t: T): R = adapter.call(this, t, null)

    override fun close() {
        adapter.close()
    }
}

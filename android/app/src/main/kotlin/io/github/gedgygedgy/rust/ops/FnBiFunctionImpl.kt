package io.github.gedgygedgy.rust.ops

internal class FnBiFunctionImpl<T, U, R> private constructor(
    private val adapter: FnAdapter<FnBiFunctionImpl<T, U, R>, T, U, R>,
) : FnBiFunction<T, U, R> {
    override fun apply(
        t: T,
        u: U,
    ): R = adapter.call(this, t, u)

    override fun close() {
        adapter.close()
    }
}

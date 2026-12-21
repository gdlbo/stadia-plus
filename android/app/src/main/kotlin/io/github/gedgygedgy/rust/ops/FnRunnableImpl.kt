package io.github.gedgygedgy.rust.ops

internal class FnRunnableImpl private constructor(
    private val adapter: FnAdapter<FnRunnableImpl, Void?, Void?, Void?>,
) : FnRunnable {
    override fun run() {
        adapter.call(this, null, null)
    }

    override fun close() {
        adapter.close()
    }
}

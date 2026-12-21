package com.nonpolynomial.btleplug.android.impl

open class ScanFilter(
    uuids: Array<String?>?,
) {
    private val uuids: Array<String?> = uuids?.copyOf() ?: emptyArray()

    open fun getUuids(): Array<String?> = uuids.copyOf(uuids.size)
}

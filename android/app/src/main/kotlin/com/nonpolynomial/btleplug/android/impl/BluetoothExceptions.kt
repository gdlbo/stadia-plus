package com.nonpolynomial.btleplug.android.impl

open class BluetoothException : RuntimeException {
    constructor() : super()
    constructor(cause: Throwable) : super(cause)
}

class NoBluetoothAdapterException : BluetoothException()

class NoSuchCharacteristicException : BluetoothException()

class NotConnectedException : BluetoothException()

class PermissionDeniedException : BluetoothException {
    constructor() : super()
    constructor(cause: Throwable) : super(cause)
}

class UnexpectedCallbackException : BluetoothException()

class UnexpectedCharacteristicException : BluetoothException()

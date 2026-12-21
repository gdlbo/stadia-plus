package com.nonpolynomial.btleplug.android.impl

import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCallback
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothGattService
import android.bluetooth.BluetoothStatusCodes
import android.os.Build
import io.github.gedgygedgy.rust.future.Future
import io.github.gedgygedgy.rust.future.SimpleFuture
import io.github.gedgygedgy.rust.stream.QueueStream
import io.github.gedgygedgy.rust.stream.Stream
import java.lang.ref.WeakReference
import java.util.LinkedList
import java.util.UUID

@Suppress("unused", "DEPRECATION", "OVERRIDE_DEPRECATION")
@SuppressLint("MissingPermission")
class Peripheral(
    private val adapter: Adapter,
    address: String,
) {
    private val device =
        checkNotNull(BluetoothAdapter.getDefaultAdapter()) { "Bluetooth adapter unavailable" }.getRemoteDevice(address)
    private var gatt: BluetoothGatt? = null

    @Volatile
    private var connected = false
    private val commandQueue = LinkedList<() -> Unit>()
    private val notificationStreams = LinkedList<WeakReference<QueueStream<BluetoothGattCharacteristic>>>()
    private var executingCommand = false
    private var commandCallback: CommandCallback? = null
    private val callback = Callback()

    fun connect(): Future<Void> =
        command { future ->
            val connectionCallback =
                object : CommandCallback() {
                    override fun onConnectionStateChange(
                        gatt: BluetoothGatt,
                        status: Int,
                        newState: Int,
                    ) = async(future) {
                        if (status != BluetoothGatt.GATT_SUCCESS || newState == BluetoothGatt.STATE_DISCONNECTED) {
                            closeGatt(gatt)
                            throw NotConnectedException()
                        }
                        if (newState == BluetoothGatt.STATE_CONNECTED) wake(future, null)
                    }
                }
            val currentGatt = gatt
            when {
                connected -> {
                    wake(future, null)
                }

                currentGatt == null -> {
                    try {
                        setCallback(connectionCallback)
                        gatt = device.connectGatt(null, false, callback)
                            ?: throw RuntimeException("Unable to connect to device")
                    } catch (ex: SecurityException) {
                        throw PermissionDeniedException(ex)
                    }
                }

                else -> {
                    setCallback(connectionCallback)
                    if (!currentGatt.connect()) throw RuntimeException("Unable to reconnect to device")
                }
            }
        }

    fun disconnect(): Future<Void> =
        command { future ->
            if (!connected) {
                wake(future, null)
            } else {
                val currentGatt = requireGatt()
                setCallback(
                    object : CommandCallback() {
                        override fun onConnectionStateChange(
                            gatt: BluetoothGatt,
                            status: Int,
                            newState: Int,
                        ) = async(future) {
                            if (status != BluetoothGatt.GATT_SUCCESS) throw RuntimeException("Unable to disconnect (status $status)")
                            if (newState == BluetoothGatt.STATE_DISCONNECTED) {
                                closeGatt(gatt)
                                wake(future, null)
                            }
                        }
                    },
                )
                currentGatt.disconnect()
            }
        }

    fun isConnected(): Boolean = connected

    fun read(uuid: UUID): Future<ByteArray> =
        command { future ->
            val currentGatt = requireGatt()
            val characteristic = characteristic(currentGatt, uuid)
            setCallback(
                object : OperationCallback<ByteArray>(future, "reading characteristic") {
                    override fun onCharacteristicRead(
                        characteristic: BluetoothGattCharacteristic,
                        value: ByteArray?,
                        status: Int,
                    ) = async(future) {
                        checkStatus(status, "read characteristic")
                        if (characteristic.uuid != uuid) throw UnexpectedCharacteristicException()
                        wake(future, value ?: throw RuntimeException("Characteristic value is null"))
                    }
                },
            )
            if (!currentGatt.readCharacteristic(characteristic)) throw RuntimeException("Unable to read characteristic")
        }

    fun write(
        uuid: UUID,
        data: ByteArray,
        writeType: Int,
    ): Future<Void> =
        command { future ->
            val currentGatt = requireGatt()
            val characteristic = characteristic(currentGatt, uuid)
            setCallback(
                object : OperationCallback<Void>(future, "writing characteristic") {
                    override fun onCharacteristicWrite(
                        characteristic: BluetoothGattCharacteristic,
                        status: Int,
                    ) = async(future) {
                        checkStatus(status, "write characteristic")
                        if (characteristic.uuid != uuid) throw UnexpectedCharacteristicException()
                        wake(future, null)
                    }
                },
            )
            val started =
                if (Build.VERSION.SDK_INT >= 33) {
                    currentGatt.writeCharacteristic(characteristic, data, writeType) == BluetoothStatusCodes.SUCCESS
                } else {
                    characteristic.value = data
                    characteristic.writeType = writeType
                    currentGatt.writeCharacteristic(characteristic)
                }
            if (!started) throw RuntimeException("Unable to write characteristic")
        }

    fun discoverServices(): Future<List<BluetoothGattService>> =
        command { future ->
            val currentGatt = requireGatt()
            setCallback(
                object : OperationCallback<List<BluetoothGattService>>(future, "discovering services") {
                    override fun onServicesDiscovered(
                        gatt: BluetoothGatt,
                        status: Int,
                    ) = async(future) {
                        checkStatus(status, "discover services")
                        wake(future, gatt.services)
                    }
                },
            )
            if (!currentGatt.discoverServices()) throw RuntimeException("Unable to discover services")
        }

    fun setCharacteristicNotification(
        uuid: UUID,
        enable: Boolean,
    ): Future<Void> =
        command { future ->
            val currentGatt = requireGatt()
            val characteristic = characteristic(currentGatt, uuid)
            if (!currentGatt.setCharacteristicNotification(characteristic, enable)) {
                throw RuntimeException("Unable to set characteristic notification")
            }
            val descriptor =
                characteristic.getDescriptor(CLIENT_CHARACTERISTIC_CONFIGURATION_DESCRIPTOR)
                    ?: throw NoSuchCharacteristicException()
            setCallback(
                object : OperationCallback<Void>(future, "setting characteristic notification") {
                    override fun onDescriptorWrite(
                        descriptor: BluetoothGattDescriptor,
                        status: Int,
                    ) = async(future) {
                        checkStatus(status, "write descriptor")
                        if (descriptor.uuid != CLIENT_CHARACTERISTIC_CONFIGURATION_DESCRIPTOR || descriptor.characteristic.uuid != uuid) {
                            throw UnexpectedCharacteristicException()
                        }
                        wake(future, null)
                    }
                },
            )
            val value =
                if (enable) {
                    BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE
                } else {
                    BluetoothGattDescriptor.DISABLE_NOTIFICATION_VALUE
                }
            if (!writeGattDescriptor(currentGatt, descriptor, value)) {
                throw RuntimeException("Unable to write client characteristic configuration descriptor")
            }
        }

    fun getNotifications(): Stream<BluetoothGattCharacteristic> {
        val stream = QueueStream<BluetoothGattCharacteristic>()
        synchronized(this) { notificationStreams.add(WeakReference(stream)) }
        return stream
    }

    fun readDescriptor(
        characteristic: UUID,
        uuid: UUID,
    ): Future<ByteArray> =
        command { future ->
            val currentGatt = requireGatt()
            val descriptor = descriptor(currentGatt, characteristic, uuid)
            setCallback(
                object : OperationCallback<ByteArray>(future, "reading descriptor") {
                    override fun onDescriptorRead(
                        descriptor: BluetoothGattDescriptor,
                        value: ByteArray?,
                        status: Int,
                    ) = async(future) {
                        checkStatus(status, "read descriptor")
                        if (descriptor.uuid != uuid ||
                            descriptor.characteristic.uuid != characteristic
                        ) {
                            throw UnexpectedCharacteristicException()
                        }
                        wake(future, value ?: throw RuntimeException("Descriptor value is null"))
                    }
                },
            )
            if (!currentGatt.readDescriptor(descriptor)) throw RuntimeException("Unable to read descriptor")
        }

    fun writeDescriptor(
        characteristic: UUID,
        uuid: UUID,
        data: ByteArray,
        writeType: Int,
    ): Future<Void> =
        command { future ->
            val currentGatt = requireGatt()
            val descriptor = descriptor(currentGatt, characteristic, uuid)
            setCallback(
                object : OperationCallback<Void>(future, "writing descriptor") {
                    override fun onDescriptorWrite(
                        descriptor: BluetoothGattDescriptor,
                        status: Int,
                    ) = async(future) {
                        checkStatus(status, "write descriptor")
                        if (descriptor.uuid != uuid ||
                            descriptor.characteristic.uuid != characteristic
                        ) {
                            throw UnexpectedCharacteristicException()
                        }
                        wake(future, null)
                    }
                },
            )
            if (!writeGattDescriptor(currentGatt, descriptor, data)) throw RuntimeException("Unable to write descriptor")
        }

    private fun writeGattDescriptor(
        gatt: BluetoothGatt,
        descriptor: BluetoothGattDescriptor,
        data: ByteArray,
    ): Boolean =
        if (Build.VERSION.SDK_INT >= 33) {
            gatt.writeDescriptor(descriptor, data) == BluetoothStatusCodes.SUCCESS
        } else {
            descriptor.value = data
            gatt.writeDescriptor(descriptor)
        }

    private fun requireGatt(): BluetoothGatt {
        if (!connected) throw NotConnectedException()
        return gatt ?: throw NotConnectedException()
    }

    private fun closeGatt(gatt: BluetoothGatt) {
        if (this.gatt === gatt) {
            this.gatt = null
            connected = false
            gatt.close()
        }
    }

    private fun checkStatus(
        status: Int,
        operation: String,
    ) {
        if (status != BluetoothGatt.GATT_SUCCESS) throw RuntimeException("Unable to $operation (status $status)")
    }

    private fun characteristic(
        gatt: BluetoothGatt,
        uuid: UUID,
    ): BluetoothGattCharacteristic =
        gatt.services
            .asSequence()
            .flatMap { it.characteristics.asSequence() }
            .firstOrNull { it.uuid == uuid }
            ?: throw NoSuchCharacteristicException()

    private fun descriptor(
        gatt: BluetoothGatt,
        characteristic: UUID,
        uuid: UUID,
    ): BluetoothGattDescriptor =
        characteristic(gatt, characteristic).descriptors.firstOrNull { it.uuid == uuid } ?: throw NoSuchCharacteristicException()

    private fun <T> command(action: (SimpleFuture<T>) -> Unit): Future<T> {
        val future = SimpleFuture<T>()
        synchronized(this) { queue { async(future) { action(future) } } }
        return future
    }

    private fun queue(action: () -> Unit) {
        if (executingCommand) {
            commandQueue.add(action)
        } else {
            executingCommand = true
            action()
        }
    }

    private fun setCallback(callback: CommandCallback) {
        assert(commandCallback == null)
        commandCallback = callback
    }

    private fun next() {
        assert(executingCommand)
        commandCallback = null
        if (commandQueue.isEmpty()) {
            executingCommand = false
        } else {
            commandQueue.removeFirst().invoke()
        }
    }

    private fun <T> wake(
        future: SimpleFuture<T>,
        result: T?,
    ) {
        future.wake(result)
        next()
    }

    private fun <T> async(
        future: SimpleFuture<T>,
        action: () -> Unit,
    ) {
        try {
            action()
        } catch (ex: Throwable) {
            future.wakeWithThrowable(ex)
            next()
        }
    }

    private inner class Callback : BluetoothGattCallback() {
        override fun onConnectionStateChange(
            gatt: BluetoothGatt,
            status: Int,
            newState: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt !== gatt) return
                when (newState) {
                    BluetoothGatt.STATE_CONNECTED -> connected = status == BluetoothGatt.GATT_SUCCESS
                    BluetoothGatt.STATE_DISCONNECTED -> connected = false
                }
                commandCallback?.onConnectionStateChange(gatt, status, newState)
            }
            when (newState) {
                BluetoothGatt.STATE_CONNECTED -> {
                    if (status ==
                        BluetoothGatt.GATT_SUCCESS
                    ) {
                        adapter.onConnectionStateChanged(device.address, true)
                    }
                }

                BluetoothGatt.STATE_DISCONNECTED -> {
                    adapter.onConnectionStateChanged(device.address, false)
                }
            }
        }

        override fun onCharacteristicRead(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            status: Int,
        ) {
            if (Build.VERSION.SDK_INT < 33) dispatchCharacteristicRead(gatt, characteristic, characteristic.value, status)
        }

        override fun onCharacteristicRead(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            value: ByteArray,
            status: Int,
        ) {
            dispatchCharacteristicRead(gatt, characteristic, value, status)
        }

        private fun dispatchCharacteristicRead(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            value: ByteArray?,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt === gatt) commandCallback?.onCharacteristicRead(characteristic, value, status)
            }
        }

        override fun onCharacteristicWrite(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt === gatt) commandCallback?.onCharacteristicWrite(characteristic, status)
            }
        }

        override fun onServicesDiscovered(
            gatt: BluetoothGatt,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt === gatt) commandCallback?.onServicesDiscovered(gatt, status)
            }
        }

        override fun onCharacteristicChanged(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
        ) {
            if (Build.VERSION.SDK_INT < 33) dispatchNotification(gatt, characteristic, characteristic.value)
        }

        override fun onCharacteristicChanged(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            value: ByteArray,
        ) {
            dispatchNotification(gatt, characteristic, value)
        }

        private fun dispatchNotification(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            value: ByteArray?,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt !== gatt) return
                val copy = BluetoothGattCharacteristic(characteristic.uuid, characteristic.properties, characteristic.permissions)
                copy.value = value?.copyOf()
                notificationStreams.forEach { it.get()?.add(copy) }
            }
        }

        override fun onDescriptorRead(
            gatt: BluetoothGatt,
            descriptor: BluetoothGattDescriptor,
            status: Int,
        ) {
            if (Build.VERSION.SDK_INT < 33) dispatchDescriptorRead(gatt, descriptor, descriptor.value, status)
        }

        override fun onDescriptorRead(
            gatt: BluetoothGatt,
            descriptor: BluetoothGattDescriptor,
            status: Int,
            value: ByteArray,
        ) {
            dispatchDescriptorRead(gatt, descriptor, value, status)
        }

        private fun dispatchDescriptorRead(
            gatt: BluetoothGatt,
            descriptor: BluetoothGattDescriptor,
            value: ByteArray?,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt === gatt) commandCallback?.onDescriptorRead(descriptor, value, status)
            }
        }

        override fun onDescriptorWrite(
            gatt: BluetoothGatt,
            descriptor: BluetoothGattDescriptor,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt === gatt) commandCallback?.onDescriptorWrite(descriptor, status)
            }
        }
    }

    private open inner class OperationCallback<T>(
        private val future: SimpleFuture<T>,
        private val operation: String,
    ) : CommandCallback() {
        override fun onConnectionStateChange(
            gatt: BluetoothGatt,
            status: Int,
            newState: Int,
        ) = async(future) {
            if (status != BluetoothGatt.GATT_SUCCESS || newState == BluetoothGatt.STATE_DISCONNECTED) {
                closeGatt(gatt)
                throw RuntimeException("Disconnected while $operation (status $status)")
            }
        }
    }

    private abstract class CommandCallback {
        open fun onConnectionStateChange(
            gatt: BluetoothGatt,
            status: Int,
            newState: Int,
        ): Unit = throw UnexpectedCallbackException()

        open fun onCharacteristicRead(
            characteristic: BluetoothGattCharacteristic,
            value: ByteArray?,
            status: Int,
        ): Unit = throw UnexpectedCallbackException()

        open fun onCharacteristicWrite(
            characteristic: BluetoothGattCharacteristic,
            status: Int,
        ): Unit = throw UnexpectedCallbackException()

        open fun onDescriptorRead(
            descriptor: BluetoothGattDescriptor,
            value: ByteArray?,
            status: Int,
        ): Unit = throw UnexpectedCallbackException()

        open fun onServicesDiscovered(
            gatt: BluetoothGatt,
            status: Int,
        ): Unit = throw UnexpectedCallbackException()

        open fun onDescriptorWrite(
            descriptor: BluetoothGattDescriptor,
            status: Int,
        ): Unit = throw UnexpectedCallbackException()
    }

    companion object {
        private val CLIENT_CHARACTERISTIC_CONFIGURATION_DESCRIPTOR = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")
    }
}

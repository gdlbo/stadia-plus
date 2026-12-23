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
import android.os.SystemClock
import android.util.Log
import io.github.gedgygedgy.rust.future.Future
import io.github.gedgygedgy.rust.future.SimpleFuture
import io.github.gedgygedgy.rust.stream.QueueStream
import io.github.gedgygedgy.rust.stream.Stream
import java.lang.ref.WeakReference
import java.util.LinkedList
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit

@Suppress("unused", "DEPRECATION", "OVERRIDE_DEPRECATION")
@SuppressLint("MissingPermission")
class Peripheral(
    private val adapter: Adapter,
    address: String,
) {
    private val device =
        (BluetoothAdapter.getDefaultAdapter() ?: throw NoBluetoothAdapterException())
            .getRemoteDevice(address)
    private var gatt: BluetoothGatt? = null

    @Volatile
    private var connected = false

    // Set for the duration of a single Callback.onConnectionStateChange dispatch to suppress the
    // adapter's DeviceDisconnected notification when that DISCONNECTED is just a retryable failed
    // connection attempt (see attemptConnect) rather than a real disconnect of a connected device.
    private var suppressDisconnectNotification = false

    // Cached connection parameters from onConnectionUpdated callback
    private var connectionInterval = -1 // in 1.25ms units
    private var connectionLatency = -1
    private var supervisionTimeout = -1 // in 10ms units

    private val commandQueue = LinkedList<() -> Unit>()
    private val notificationStreams = LinkedList<WeakReference<QueueStream<BluetoothGattCharacteristic>>>()
    private var executingCommand = false
    private var commandCallback: CommandCallback? = null
    private val callback = Callback()

    fun connect(): Future<Void> {
        val future = SimpleFuture<Void>()
        synchronized(this) { queueCommand { attemptConnect(future, 0) } }
        return future
    }

    private fun attemptConnect(
        future: SimpleFuture<Void>,
        attempt: Int,
    ): Unit = asyncWithFuture(future) {
        val attemptStartMs = SystemClock.elapsedRealtime()
        val connectionCallback =
            object : CommandCallback(future) {
                override fun onConnectionStateChange(
                    gatt: BluetoothGatt,
                    status: Int,
                    newState: Int,
                ) = asyncWithFuture(future) {
                    if (status != BluetoothGatt.GATT_SUCCESS) {
                        val attemptElapsedMs = SystemClock.elapsedRealtime() - attemptStartMs
                        if (newState == BluetoothGatt.STATE_DISCONNECTED &&
                            shouldRetryConnect(status, attempt, attemptElapsedMs)
                        ) {
                            closeGatt(gatt)
                            commandCallback = null
                            suppressDisconnectNotification = true
                            // Not kept: nothing here needs to cancel a pending retry, and a
                            // pending retry already holds a reference to this Peripheral via
                            // the closure, keeping it alive until it runs.
                            RETRY_EXECUTOR.schedule(
                                {
                                    dispatchToCommandCallback("connectRetry") {
                                        synchronized(this@Peripheral) {
                                            attemptConnect(future, attempt + 1)
                                        }
                                    }
                                },
                                CONNECT_RETRY_DELAY_MS,
                                TimeUnit.MILLISECONDS,
                            )
                            return@asyncWithFuture
                        }
                        closeGatt(gatt)
                        throw NotConnectedException()
                    }
                    if (newState == BluetoothGatt.STATE_CONNECTED) wakeCommand(future, null)
                }
            }
        val currentGatt = gatt
        when {
            connected -> {
                wakeCommand(future, null)
            }

            currentGatt == null -> {
                try {
                    setCommandCallback(connectionCallback)
                    gatt =
                        device.connectGatt(null, false, callback)
                            ?: throw NotConnectedException()
                } catch (ex: SecurityException) {
                    throw PermissionDeniedException(ex)
                }
            }

            else -> {
                setCommandCallback(connectionCallback)
                if (!currentGatt.connect()) throw RuntimeException("Unable to reconnect to device")
            }
        }
    }

    fun disconnect(): Future<Void> =
        command { future ->
            if (!connected) {
                wakeCommand(future, null)
            } else {
                val currentGatt = requireGatt()
                setCommandCallback(
                    object : CommandCallback(future) {
                        override fun onConnectionStateChange(
                            gatt: BluetoothGatt,
                            status: Int,
                            newState: Int,
                        ) = asyncWithFuture(future) {
                            if (status != BluetoothGatt.GATT_SUCCESS) {
                                throw RuntimeException("Unable to disconnect (status $status)")
                            }
                            if (newState == BluetoothGatt.STATE_DISCONNECTED) {
                                closeGatt(gatt)
                                wakeCommand(future, null)
                            }
                        }
                    },
                )
                currentGatt.disconnect()
            }
        }

    fun isConnected(): Boolean = connected

    fun getDeviceName(): String? = device.name

    /**
     * Returns cached connection parameters as [interval, latency, timeout],
     * or null if not yet available. Interval is in 1.25ms units, timeout in 10ms units.
     */
    @Synchronized
    fun getConnectionParameters(): IntArray? {
        if (connectionInterval < 0) return null
        return intArrayOf(connectionInterval, connectionLatency, supervisionTimeout)
    }

    /**
     * Request a connection priority change.
     * @param priority 0=BALANCED, 1=HIGH, 2=LOW_POWER
     */
    @Synchronized
    fun requestConnectionPriority(priority: Int): Boolean {
        if (!connected) throw NotConnectedException()
        return requireGatt().requestConnectionPriority(priority)
    }

    fun requestMtu(mtu: Int): Future<Int> =
        command { future ->
            val currentGatt = requireGatt()
            setCommandCallback(
                object : CommandCallback(future) {
                    override fun onMtuChanged(
                        mtu: Int,
                        status: Int,
                    ) = asyncWithFuture(future) {
                        checkStatus(status, "negotiate MTU")
                        wakeCommand(future, mtu)
                    }
                },
            )
            if (!currentGatt.requestMtu(mtu)) throw RuntimeException("Unable to request MTU")
        }

    fun read(uuid: UUID): Future<ByteArray> =
        command { future ->
            val currentGatt = requireGatt()
            val characteristic = characteristic(currentGatt, uuid)
            setCommandCallback(
                object : CommandCallback(future) {
                    override fun onCharacteristicRead(
                        characteristic: BluetoothGattCharacteristic,
                        value: ByteArray?,
                        status: Int,
                    ) = asyncWithFuture(future) {
                        checkStatus(status, "read characteristic")
                        if (characteristic.uuid != uuid) throw UnexpectedCharacteristicException()
                        wakeCommand(future, value ?: throw RuntimeException("Characteristic value is null"))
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
            setCommandCallback(
                object : CommandCallback(future) {
                    override fun onCharacteristicWrite(
                        characteristic: BluetoothGattCharacteristic,
                        status: Int,
                    ) = asyncWithFuture(future) {
                        checkStatus(status, "write characteristic")
                        if (characteristic.uuid != uuid) throw UnexpectedCharacteristicException()
                        wakeCommand(future, null)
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
            setCommandCallback(
                object : CommandCallback(future) {
                    override fun onServicesDiscovered(
                        gatt: BluetoothGatt,
                        status: Int,
                    ) = asyncWithFuture(future) {
                        checkStatus(status, "discover services")
                        wakeCommand(future, gatt.services)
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
            setCommandCallback(
                object : CommandCallback(future) {
                    override fun onDescriptorWrite(
                        descriptor: BluetoothGattDescriptor,
                        status: Int,
                    ) = asyncWithFuture(future) {
                        checkStatus(status, "write descriptor")
                        if (descriptor.uuid != CLIENT_CHARACTERISTIC_CONFIGURATION_DESCRIPTOR ||
                            descriptor.characteristic.uuid != uuid
                        ) {
                            throw UnexpectedCharacteristicException()
                        }
                        wakeCommand(future, null)
                    }
                },
            )
            val value =
                when {
                    !enable -> BluetoothGattDescriptor.DISABLE_NOTIFICATION_VALUE
                    characteristic.properties and BluetoothGattCharacteristic.PROPERTY_INDICATE != 0 ->
                        BluetoothGattDescriptor.ENABLE_INDICATION_VALUE

                    else -> BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE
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
            setCommandCallback(
                object : CommandCallback(future) {
                    override fun onDescriptorRead(
                        descriptor: BluetoothGattDescriptor,
                        value: ByteArray?,
                        status: Int,
                    ) = asyncWithFuture(future) {
                        checkStatus(status, "read descriptor")
                        if (descriptor.uuid != uuid ||
                            descriptor.characteristic.uuid != characteristic
                        ) {
                            throw UnexpectedCharacteristicException()
                        }
                        wakeCommand(future, value ?: throw RuntimeException("Descriptor value is null"))
                    }
                },
            )
            if (!currentGatt.readDescriptor(descriptor)) throw RuntimeException("Unable to read descriptor")
        }

    fun writeDescriptor(
        characteristic: UUID,
        uuid: UUID,
        data: ByteArray,
    ): Future<Void> =
        command { future ->
            val currentGatt = requireGatt()
            val descriptor = descriptor(currentGatt, characteristic, uuid)
            setCommandCallback(
                object : CommandCallback(future) {
                    override fun onDescriptorWrite(
                        descriptor: BluetoothGattDescriptor,
                        status: Int,
                    ) = asyncWithFuture(future) {
                        checkStatus(status, "write descriptor")
                        if (descriptor.uuid != uuid ||
                            descriptor.characteristic.uuid != characteristic
                        ) {
                            throw UnexpectedCharacteristicException()
                        }
                        wakeCommand(future, null)
                    }
                },
            )
            if (!writeGattDescriptor(currentGatt, descriptor, data)) throw RuntimeException("Unable to write descriptor")
        }

    fun readRemoteRssi(): Future<Int> =
        command { future ->
            val currentGatt = requireGatt()
            setCommandCallback(
                object : CommandCallback(future) {
                    override fun onReadRemoteRssi(
                        rssi: Int,
                        status: Int,
                    ) = asyncWithFuture(future) {
                        checkStatus(status, "read remote RSSI")
                        wakeCommand(future, rssi)
                    }
                },
            )
            if (!currentGatt.readRemoteRssi()) throw RuntimeException("Unable to read remote RSSI")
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
        characteristic(gatt, characteristic).descriptors.firstOrNull { it.uuid == uuid }
            ?: throw NoSuchCharacteristicException()

    private fun <T> command(action: (SimpleFuture<T>) -> Unit): Future<T> {
        val future = SimpleFuture<T>()
        synchronized(this) { queueCommand { asyncWithFuture(future) { action(future) } } }
        return future
    }

    private fun queueCommand(action: () -> Unit) {
        if (executingCommand) {
            commandQueue.add(action)
        } else {
            executingCommand = true
            action()
        }
    }

    private fun setCommandCallback(callback: CommandCallback) {
        assert(commandCallback == null)
        commandCallback = callback
    }

    private fun runNextCommand() {
        assert(executingCommand)
        commandCallback = null
        if (commandQueue.isEmpty()) {
            executingCommand = false
        } else {
            commandQueue.removeFirst().invoke()
        }
    }

    private fun <T> wakeCommand(
        future: SimpleFuture<T>,
        result: T?,
    ) {
        future.wake(result)
        runNextCommand()
    }

    private fun <T> asyncWithFuture(
        future: SimpleFuture<T>,
        action: () -> Unit,
    ) {
        try {
            action()
        } catch (ex: Throwable) {
            future.wakeWithThrowable(ex)
            runNextCommand()
        }
    }

    // Every BluetoothGattCallback method below runs on the Binder thread: none of them may let
    // a Throwable escape, or the process crashes. dispatchToCommandCallback is the single
    // choke point that guarantees that for calls forwarded into a CommandCallback.
    private fun dispatchToCommandCallback(
        callbackName: String,
        dispatch: () -> Unit,
    ) {
        try {
            dispatch()
        } catch (ex: Throwable) {
            Log.e(TAG, "Unexpected exception dispatching $callbackName", ex)
        }
    }

    private inner class Callback : BluetoothGattCallback() {
        override fun onConnectionStateChange(
            gatt: BluetoothGatt,
            status: Int,
            newState: Int,
        ) {
            val suppressDisconnectNotification: Boolean
            val nowConnected: Boolean
            synchronized(this@Peripheral) {
                // connectGatt is always called (and its result assigned to this.gatt)
                // while holding this same lock, so a callback for a superseded/stale gatt (e.g.
                // a retry already moved on to a new connectGatt) can be safely ignored here.
                if (this@Peripheral.gatt !== gatt) {
                    Log.w(TAG, "Ignoring onConnectionStateChange for stale gatt")
                    return
                }
                when (newState) {
                    BluetoothGatt.STATE_CONNECTED -> connected = true
                    BluetoothGatt.STATE_DISCONNECTED -> connected = false
                }
                // Reset before dispatch; the command callback below sets it back to true if needed.
                this@Peripheral.suppressDisconnectNotification = false
                commandCallback?.let { callback ->
                    dispatchToCommandCallback("onConnectionStateChange") {
                        callback.onConnectionStateChange(gatt, status, newState)
                    }
                }
                // Close it, or the client stays registered with Android and leaks.
                if (newState == BluetoothGatt.STATE_DISCONNECTED && this@Peripheral.gatt === gatt) {
                    closeGatt(gatt)
                }
                suppressDisconnectNotification = this@Peripheral.suppressDisconnectNotification
                // A failed connect closes the gatt and clears `connected` even if the state was CONNECTED.
                nowConnected = connected
            }
            when (newState) {
                BluetoothGatt.STATE_CONNECTED -> {
                    if (nowConnected) adapter.onConnectionStateChanged(device.address, true)
                }

                BluetoothGatt.STATE_DISCONNECTED -> {
                    if (!suppressDisconnectNotification) {
                        adapter.onConnectionStateChanged(device.address, false)
                    }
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
                if (this@Peripheral.gatt !== gatt) return
                commandCallback?.let { callback ->
                    dispatchToCommandCallback("onCharacteristicRead") {
                        callback.onCharacteristicRead(characteristic, value, status)
                    }
                }
            }
        }

        override fun onCharacteristicWrite(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt !== gatt) return
                commandCallback?.let { callback ->
                    dispatchToCommandCallback("onCharacteristicWrite") {
                        callback.onCharacteristicWrite(characteristic, status)
                    }
                }
            }
        }

        override fun onServicesDiscovered(
            gatt: BluetoothGatt,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt !== gatt) return
                commandCallback?.let { callback ->
                    dispatchToCommandCallback("onServicesDiscovered") {
                        callback.onServicesDiscovered(gatt, status)
                    }
                }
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
                if (this@Peripheral.gatt !== gatt) return
                commandCallback?.let { callback ->
                    dispatchToCommandCallback("onDescriptorRead") {
                        callback.onDescriptorRead(descriptor, value, status)
                    }
                }
            }
        }

        override fun onDescriptorWrite(
            gatt: BluetoothGatt,
            descriptor: BluetoothGattDescriptor,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt !== gatt) return
                commandCallback?.let { callback ->
                    dispatchToCommandCallback("onDescriptorWrite") {
                        callback.onDescriptorWrite(descriptor, status)
                    }
                }
            }
        }

        override fun onMtuChanged(
            gatt: BluetoothGatt,
            mtu: Int,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt !== gatt) return
                commandCallback?.let { callback ->
                    dispatchToCommandCallback("onMtuChanged") {
                        callback.onMtuChanged(mtu, status)
                    }
                }
            }
        }

        override fun onReadRemoteRssi(
            gatt: BluetoothGatt,
            rssi: Int,
            status: Int,
        ) {
            synchronized(this@Peripheral) {
                if (this@Peripheral.gatt !== gatt) return
                commandCallback?.let { callback ->
                    dispatchToCommandCallback("onReadRemoteRssi") {
                        callback.onReadRemoteRssi(rssi, status)
                    }
                }
            }
        }

        // Note: onConnectionUpdated is a hidden API in BluetoothGattCallback — no override.
        fun onConnectionUpdated(
            gatt: BluetoothGatt,
            interval: Int,
            latency: Int,
            timeout: Int,
            status: Int,
        ) {
            if (status == BluetoothGatt.GATT_SUCCESS) {
                synchronized(this@Peripheral) {
                    connectionInterval = interval
                    connectionLatency = latency
                    supervisionTimeout = timeout
                }
            }
        }
    }

    private abstract inner class CommandCallback(
        private val future: SimpleFuture<*>,
    ) {
        // Default: a disconnect during any command this base isn't overridden for (i.e. every
        // command except connect/disconnect themselves, which override this) fails that
        // command's future with NotConnectedException and advances the queue, instead of relying
        // on each subclass to remember to override this. connect/disconnect have their own
        // onConnectionStateChange semantics and override this method entirely.
        open fun onConnectionStateChange(
            gatt: BluetoothGatt,
            status: Int,
            newState: Int,
        ) {
            if (newState == BluetoothGatt.STATE_DISCONNECTED) {
                asyncWithFuture(future) {
                    closeGatt(gatt)
                    throw NotConnectedException()
                }
            }
        }

        // The following are stray/unsolicited callbacks for a command that didn't ask for them
        // (e.g. an onMtuChanged arriving while a read() is in flight). They're logged and
        // ignored rather than failing the in-flight command or throwing, since they aren't
        // evidence that the in-flight command itself failed.
        open fun onCharacteristicRead(
            characteristic: BluetoothGattCharacteristic,
            value: ByteArray?,
            status: Int,
        ) {
            Log.w(TAG, "Unexpected onCharacteristicRead callback")
        }

        open fun onCharacteristicWrite(
            characteristic: BluetoothGattCharacteristic,
            status: Int,
        ) {
            Log.w(TAG, "Unexpected onCharacteristicWrite callback")
        }

        open fun onDescriptorRead(
            descriptor: BluetoothGattDescriptor,
            value: ByteArray?,
            status: Int,
        ) {
            Log.w(TAG, "Unexpected onDescriptorRead callback")
        }

        open fun onServicesDiscovered(
            gatt: BluetoothGatt,
            status: Int,
        ) {
            Log.w(TAG, "Unexpected onServicesDiscovered callback")
        }

        open fun onDescriptorWrite(
            descriptor: BluetoothGattDescriptor,
            status: Int,
        ) {
            Log.w(TAG, "Unexpected onDescriptorWrite callback")
        }

        open fun onMtuChanged(
            mtu: Int,
            status: Int,
        ) {
            Log.w(TAG, "Unexpected onMtuChanged callback")
        }

        open fun onReadRemoteRssi(
            rssi: Int,
            status: Int,
        ) {
            Log.w(TAG, "Unexpected onReadRemoteRssi callback")
        }
    }

    companion object {
        private const val TAG = "Peripheral"
        private val CLIENT_CHARACTERISTIC_CONFIGURATION_DESCRIPTOR =
            UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")

        // 0x3E is the HCI reason for a connection that failed to be established; Android usually
        // surfaces it as its generic GATT_ERROR (133), which is not itself a public API constant.
        // Both can be reported for a connection attempt that never reached STATE_CONNECTED, typically
        // because the peripheral missed the first connection events. connect() retries on these
        // instead of surfacing a spurious failure, but only when the failed attempt was fast: on
        // Android <= 14 a ~30s direct-connect timeout is also reported as 133, and retrying that would
        // turn a connect to an absent device into a ~90s wait.
        private const val GATT_ERROR = 133
        private const val HCI_ERR_CONNECTION_FAILED_ESTABLISHMENT = 0x3e
        private const val MAX_CONNECT_RETRIES = 2 // up to 3 total connect attempts
        private const val CONNECT_RETRY_DELAY_MS = 200L
        private const val CONNECT_RETRY_MAX_ELAPSED_MS = 10_000L

        // Library-owned scheduler for connect retries: deliberately not tied to any app's main
        // looper, since an app that blocks its main thread while awaiting connect() would otherwise
        // deadlock waiting for its own looper to run the retry.
        private val RETRY_EXECUTOR: ScheduledExecutorService =
            Executors.newSingleThreadScheduledExecutor { runnable ->
                Thread(runnable, "btleplug-connect-retry").apply { isDaemon = true }
            }

        private fun shouldRetryConnect(
            status: Int,
            attempt: Int,
            attemptElapsedMs: Long,
        ): Boolean {
            if (attempt >= MAX_CONNECT_RETRIES) return false
            if (status != GATT_ERROR && status != HCI_ERR_CONNECTION_FAILED_ESTABLISHMENT) return false
            return attemptElapsedMs < CONNECT_RETRY_MAX_ELAPSED_MS
        }
    }
}

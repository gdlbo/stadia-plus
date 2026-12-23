package dev.stadia.hidconfig.input

import android.content.Context
import android.hardware.input.InputManager
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent

internal data class GamepadState(
    val leftX: Float = 0f,
    val leftY: Float = 0f,
    val rightX: Float = 0f,
    val rightY: Float = 0f,
    val leftTrigger: Float = 0f,
    val rightTrigger: Float = 0f,
    val buttons: Long = 0,
    val connected: Boolean = false,
    // Median report interval / data age / latency estimate in ms,
    // -1 while there are not enough samples yet.
    val intervalMs: Float = -1f,
    val ageMs: Float = -1f,
    val estimateMs: Float = -1f,
)

internal class GamepadInput(
    context: Context,
    private val publish: (GamepadState) -> Unit,
) : InputManager.InputDeviceListener {
    private val manager = context.getSystemService(InputManager::class.java)
    private var selectedDevice: Int? = null
    private var axes = GamepadState()
    private var keyButtons = 0L
    private var hatButtons = 0L
    private var lastEventTime: Long? = null
    private val intervals = ArrayDeque<Long>()
    private val ages = ArrayDeque<Long>()

    fun resume() {
        manager?.registerInputDeviceListener(this, Handler(Looper.getMainLooper()))
    }

    fun pause() {
        manager?.unregisterInputDeviceListener(this)
        reset()
    }

    fun onMotion(event: MotionEvent): Boolean {
        val device = event.device ?: return false
        if (!device.isGamepad() ||
            !hasSource(event.source, InputDevice.SOURCE_JOYSTICK) ||
            event.actionMasked != MotionEvent.ACTION_MOVE
        ) {
            return false
        }
        select(device.id)
        // Historical samples carry their own event times, so intervals
        // stay honest even when Android batches delivery to vsync.
        for (i in 0 until event.historySize) {
            observe(event.getHistoricalEventTime(i), countAge = false)
        }
        observe(event.eventTime, countAge = true)
        val hatX = event.getAxisValue(MotionEvent.AXIS_HAT_X)
        val hatY = event.getAxisValue(MotionEvent.AXIS_HAT_Y)
        hatButtons = 0
        if (hatX < -0.5f) hatButtons = hatButtons or (1L shl 13)
        if (hatX > 0.5f) hatButtons = hatButtons or (1L shl 14)
        if (hatY < -0.5f) hatButtons = hatButtons or (1L shl 11)
        if (hatY > 0.5f) hatButtons = hatButtons or (1L shl 12)
        axes =
            GamepadState(
                leftX = event.getAxisValue(MotionEvent.AXIS_X),
                leftY = event.getAxisValue(MotionEvent.AXIS_Y),
                rightX = axis(event, device, MotionEvent.AXIS_Z, MotionEvent.AXIS_RX),
                rightY = axis(event, device, MotionEvent.AXIS_RZ, MotionEvent.AXIS_RY),
                leftTrigger = axis(event, device, MotionEvent.AXIS_LTRIGGER, MotionEvent.AXIS_BRAKE),
                rightTrigger = axis(event, device, MotionEvent.AXIS_RTRIGGER, MotionEvent.AXIS_GAS),
            )
        publishState()
        return true
    }

    fun onKey(event: KeyEvent): Boolean {
        val device = event.device ?: return false
        if (!device.isGamepad()) return false
        val index = GAMEPAD_KEYS.indexOf(event.keyCode)
        if (index < 0 || (event.action != KeyEvent.ACTION_DOWN && event.action != KeyEvent.ACTION_UP)) return false
        select(device.id)
        observe(event.eventTime, countAge = true)
        val bit = 1L shl index
        keyButtons = if (event.action == KeyEvent.ACTION_DOWN) keyButtons or bit else keyButtons and bit.inv()
        publishState()
        return true
    }

    override fun onInputDeviceAdded(deviceId: Int) = Unit

    override fun onInputDeviceChanged(deviceId: Int) {
        if (selectedDevice == deviceId && manager?.getInputDevice(deviceId)?.isGamepad() != true) reset()
    }

    override fun onInputDeviceRemoved(deviceId: Int) {
        if (selectedDevice == deviceId) reset()
    }

    private fun select(deviceId: Int) {
        if (selectedDevice != deviceId) {
            reset()
            selectedDevice = deviceId
        }
    }

    private fun observe(
        eventTime: Long,
        countAge: Boolean,
    ) {
        lastEventTime?.let { previous ->
            val interval = eventTime - previous
            if (interval in 1..999) {
                intervals.addLast(interval)
                while (intervals.size > 120) intervals.removeFirst()
            }
        }
        if (eventTime > (lastEventTime ?: Long.MIN_VALUE)) lastEventTime = eventTime
        if (countAge) {
            val age = SystemClock.uptimeMillis() - eventTime
            if (age in 0..999) {
                ages.addLast(age)
                while (ages.size > 120) ages.removeFirst()
            }
        }
    }

    private fun median(values: ArrayDeque<Long>): Float = if (values.size < 10) -1f else values.sorted()[values.size / 2].toFloat()

    private fun reset() {
        val wasConnected = selectedDevice != null
        selectedDevice = null
        keyButtons = 0
        hatButtons = 0
        lastEventTime = null
        intervals.clear()
        ages.clear()
        axes = GamepadState()
        if (wasConnected) publish(axes)
    }

    private fun publishState() {
        val interval = median(intervals)
        val age = median(ages)
        // An input lands uniformly between reports, so it waits half an
        // interval on average; the data is then age-old on delivery.
        // The physical press moment is not visible to Android apps.
        val estimate = if (interval >= 0f && age >= 0f) age + interval / 2f else -1f
        publish(
            axes.copy(
                buttons = keyButtons or hatButtons,
                connected = true,
                intervalMs = interval,
                ageMs = age,
                estimateMs = estimate,
            ),
        )
    }

    private fun InputDevice.isGamepad(): Boolean =
        hasSource(sources, InputDevice.SOURCE_GAMEPAD) || hasSource(sources, InputDevice.SOURCE_JOYSTICK)

    private fun hasSource(
        sources: Int,
        source: Int,
    ): Boolean = sources and source == source

    private fun axis(
        event: MotionEvent,
        device: InputDevice,
        preferred: Int,
        fallback: Int,
    ): Float = event.getAxisValue(if (device.getMotionRange(preferred, event.source) != null) preferred else fallback)

    private companion object {
        // Bit order is shared with Slint's tester and Rust's updateGamepad entry point.
        val GAMEPAD_KEYS =
            intArrayOf(
                KeyEvent.KEYCODE_BUTTON_A,
                KeyEvent.KEYCODE_BUTTON_B,
                KeyEvent.KEYCODE_BUTTON_X,
                KeyEvent.KEYCODE_BUTTON_Y,
                KeyEvent.KEYCODE_BUTTON_L1,
                KeyEvent.KEYCODE_BUTTON_R1,
                KeyEvent.KEYCODE_BUTTON_THUMBL,
                KeyEvent.KEYCODE_BUTTON_THUMBR,
                KeyEvent.KEYCODE_BUTTON_START,
                KeyEvent.KEYCODE_BUTTON_SELECT,
                KeyEvent.KEYCODE_BUTTON_MODE,
                KeyEvent.KEYCODE_DPAD_UP,
                KeyEvent.KEYCODE_DPAD_DOWN,
                KeyEvent.KEYCODE_DPAD_LEFT,
                KeyEvent.KEYCODE_DPAD_RIGHT,
                KeyEvent.KEYCODE_BUTTON_1,
                KeyEvent.KEYCODE_BUTTON_2,
            )
    }
}

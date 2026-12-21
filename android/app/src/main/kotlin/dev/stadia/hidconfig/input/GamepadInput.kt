package dev.stadia.hidconfig.input

import android.content.Context
import android.hardware.input.InputManager
import android.os.Handler
import android.os.Looper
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

    fun resume() {
        manager?.registerInputDeviceListener(this, Handler(Looper.getMainLooper()))
    }

    fun pause() {
        manager?.unregisterInputDeviceListener(this)
        reset()
    }

    fun onMotion(event: MotionEvent): Boolean {
        val device = event.device ?: return false
        if (!device.isGamepad() || !hasSource(event.source, InputDevice.SOURCE_JOYSTICK) ||
            event.actionMasked != MotionEvent.ACTION_MOVE
        ) {
            return false
        }
        select(device.id)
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

    private fun reset() {
        val wasConnected = selectedDevice != null
        selectedDevice = null
        keyButtons = 0
        hatButtons = 0
        axes = GamepadState()
        if (wasConnected) publish(axes)
    }

    private fun publishState() = publish(axes.copy(buttons = keyButtons or hatButtons, connected = true))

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

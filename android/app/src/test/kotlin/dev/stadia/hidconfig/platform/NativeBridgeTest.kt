package dev.stadia.hidconfig.platform

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.reflect.Modifier

class NativeBridgeTest {
    @Test
    fun rustCanFindBluetoothAndUsbEntryPoints() {
        val bridge = load("dev.stadia.hidconfig.platform.NativeBridge")
        val usb = load("dev.stadia.hidconfig.UsbHid")
        assertStaticMethod(bridge, "blePreflight", String::class.java)
        assertStaticMethod(bridge, "requestBluetoothAccess", String::class.java)
        assertStaticMethod(bridge, "savePref", Void.TYPE, String::class.java, Int::class.javaPrimitiveType!!)
        assertStaticMethod(bridge, "pasteText", String::class.java)
        assertStaticMethod(bridge, "pickFirmwareFile", Void.TYPE)
        assertStaticMethod(usb, "open", String::class.java)
        assertStaticMethod(usb, "requestAccess", String::class.java)
        assertStaticMethod(usb, "command", ByteArray::class.java, ByteArray::class.java)
        assertStaticMethod(usb, "close", Void.TYPE)
        assertStaticMethod(usb, "hasUsbDevice", Boolean::class.javaPrimitiveType!!, Int::class.javaPrimitiveType!!, Int::class.javaPrimitiveType!!)
        assertStaticMethod(usb, "usbDeviceProduct", String::class.java, Int::class.javaPrimitiveType!!, Int::class.javaPrimitiveType!!)
        assertStaticMethod(usb, "requestFlashAccess", String::class.java, Int::class.javaPrimitiveType!!, Int::class.javaPrimitiveType!!)
        assertStaticMethod(usb, "openRawHid", String::class.java, Int::class.javaPrimitiveType!!, Int::class.javaPrimitiveType!!)
        assertStaticMethod(usb, "writeRawHid", String::class.java, ByteArray::class.java)
        assertStaticMethod(usb, "readRawHid", ByteArray::class.java, Int::class.javaPrimitiveType!!)
        assertStaticMethod(usb, "closeRawHid", Void.TYPE)
    }

    @Test
    fun kotlinDeclaresTheNativeInitializerOnTheBridgeClass() {
        val bridge = load("dev.stadia.hidconfig.platform.NativeBridge")
        val init = bridge.getDeclaredMethod("initJavaBridge", Class::class.java)
        assertTrue(Modifier.isNative(init.modifiers))
        assertTrue(Modifier.isStatic(init.modifiers))
        assertEquals(Void.TYPE, init.returnType)
    }

    private fun load(name: String): Class<*> = Class.forName(name, false, javaClass.classLoader)

    private fun assertStaticMethod(
        owner: Class<*>,
        name: String,
        returnType: Class<*>,
        vararg parameters: Class<*>,
    ) {
        val method = owner.getDeclaredMethod(name, *parameters)
        assertTrue(Modifier.isStatic(method.modifiers))
        assertEquals(returnType, method.returnType)
    }
}

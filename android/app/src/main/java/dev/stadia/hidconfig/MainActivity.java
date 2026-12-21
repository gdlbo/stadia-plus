package dev.stadia.hidconfig;

import android.Manifest;
import android.app.NativeActivity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.LocaleList;
import android.os.Bundle;
import android.view.HapticFeedbackConstants;
import android.content.res.Resources;
import android.util.Log;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;

/**
 * NativeActivity subclass that asks for the Bluetooth runtime permissions
 * required by Android 12+ before the Rust/Slint code starts scanning.
 */
public class MainActivity extends NativeActivity {
    private static final int REQ_BLE = 1;
    private static final int REQ_ENABLE_BT = 2;

    static {
        System.loadLibrary("stadia_hid_config_android");
    }

    /** Implemented in the Rust cdylib; must run on the Java thread. */
    private static native void initBle();
    private static native void setBleAddress(String address);
    private static native void setSystemLanguage(String language);
    private static native void setSystemDark(boolean dark);
    private static native void setSystemAccents(int[] colors);

    private static MainActivity instance;
    private static native void updateGamepad(float lx, float ly, float rx, float ry,
            float lt, float rt, long buttons, boolean connected);

    private long gamepadButtons;
    private float[] gamepadAxes = new float[6];

    private static final int[] GAMEPAD_KEYS = {
            KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_BUTTON_B,
            KeyEvent.KEYCODE_BUTTON_X, KeyEvent.KEYCODE_BUTTON_Y,
            KeyEvent.KEYCODE_BUTTON_L1, KeyEvent.KEYCODE_BUTTON_R1,
            KeyEvent.KEYCODE_BUTTON_THUMBL, KeyEvent.KEYCODE_BUTTON_THUMBR,
            KeyEvent.KEYCODE_BUTTON_START, KeyEvent.KEYCODE_BUTTON_SELECT,
            KeyEvent.KEYCODE_BUTTON_MODE, KeyEvent.KEYCODE_DPAD_UP,
            KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.KEYCODE_DPAD_LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT, KeyEvent.KEYCODE_BUTTON_1,
            KeyEvent.KEYCODE_BUTTON_2
    };

    private boolean isGamepad(InputDevice device) {
        return device != null && ((device.getSources() & InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD
                || (device.getSources() & InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK);
    }

    private void publishGamepad() {
        updateGamepad(gamepadAxes[0], gamepadAxes[1], gamepadAxes[2], gamepadAxes[3],
                gamepadAxes[4], gamepadAxes[5], gamepadButtons, true);
    }

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent event) {
        InputDevice device = event.getDevice();
        if (isGamepad(device) && (event.getSource() & InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK
                && event.getAction() == MotionEvent.ACTION_MOVE) {
            gamepadAxes[0] = event.getAxisValue(MotionEvent.AXIS_X);
            gamepadAxes[1] = event.getAxisValue(MotionEvent.AXIS_Y);
            gamepadAxes[2] = event.getAxisValue(MotionEvent.AXIS_Z);
            gamepadAxes[3] = event.getAxisValue(MotionEvent.AXIS_RZ);
            gamepadAxes[4] = event.getAxisValue(MotionEvent.AXIS_LTRIGGER);
            gamepadAxes[5] = event.getAxisValue(MotionEvent.AXIS_RTRIGGER);
            if (event.getAxisValue(MotionEvent.AXIS_HAT_X) < -0.5f) gamepadButtons |= 1L << 13;
            else gamepadButtons &= ~(1L << 13);
            if (event.getAxisValue(MotionEvent.AXIS_HAT_X) > 0.5f) gamepadButtons |= 1L << 14;
            else gamepadButtons &= ~(1L << 14);
            if (event.getAxisValue(MotionEvent.AXIS_HAT_Y) < -0.5f) gamepadButtons |= 1L << 11;
            else gamepadButtons &= ~(1L << 11);
            if (event.getAxisValue(MotionEvent.AXIS_HAT_Y) > 0.5f) gamepadButtons |= 1L << 12;
            else gamepadButtons &= ~(1L << 12);
            publishGamepad();
            return true;
        }
        return super.dispatchGenericMotionEvent(event);
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        InputDevice device = event.getDevice();
        if (isGamepad(device)) {
            for (int index = 0; index < GAMEPAD_KEYS.length; index++) {
                if (event.getKeyCode() == GAMEPAD_KEYS[index]) {
                    if (event.getAction() == KeyEvent.ACTION_DOWN) gamepadButtons |= 1L << index;
                    else if (event.getAction() == KeyEvent.ACTION_UP) gamepadButtons &= ~(1L << index);
                    publishGamepad();
                    return true;
                }
            }
        }
        return super.dispatchKeyEvent(event);
    }

    /** Hand the bonded Stadia controller address to the BLE transport. */
    private void updateBleAddress() {
        try {
            BluetoothManager bm = (BluetoothManager) getSystemService(Context.BLUETOOTH_SERVICE);
            BluetoothAdapter adapter = bm != null ? bm.getAdapter() : null;
            if (adapter == null) {
                return;
            }
            for (BluetoothDevice device : adapter.getBondedDevices()) {
                String name = device.getName();
                if (name != null && name.startsWith("Stadia")) {
                    setBleAddress(device.getAddress());
                    Log.i("StadiaHidConfig", "bonded controller: " + device.getAddress());
                    return;
                }
            }
            setBleAddress(""); // no bonded controller: clear the cached address
        } catch (SecurityException e) {
            Log.w("StadiaHidConfig", "no BLUETOOTH_CONNECT for bonded scan", e);
        }
    }

    /**
     * Language the user prefers for this app. On Android 13+ this reflects the
     * per-app language chosen in system settings (see locales_config.xml);
     * earlier versions use the first system locale.
     */
    private String preferredLanguage() {
        LocaleList locales = getResources().getConfiguration().getLocales();
        return locales.isEmpty() ? "en" : locales.get(0).getLanguage();
    }

    /**
     * Publishes the Material You accent palette (Android 12+) as light/dark
     * pairs: primary, on-primary, primary container, on-primary container,
     * secondary container, on-secondary container.
     */
    private void publishDynamicColors() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return;
        Resources r = getResources();
        Resources.Theme th = getTheme();
        int white = 0xFFFFFFFF;
        int[] colors = {
            r.getColor(android.R.color.system_accent1_600, th), r.getColor(android.R.color.system_accent1_200, th),
            white, r.getColor(android.R.color.system_accent1_800, th),
            r.getColor(android.R.color.system_accent1_100, th), r.getColor(android.R.color.system_accent1_700, th),
            r.getColor(android.R.color.system_accent1_900, th), r.getColor(android.R.color.system_accent1_100, th),
            r.getColor(android.R.color.system_accent2_100, th), r.getColor(android.R.color.system_accent2_700, th),
            r.getColor(android.R.color.system_accent2_900, th), r.getColor(android.R.color.system_accent2_100, th),
        };
        setSystemAccents(colors);
    }

    /**
     * Called from Rust (UI thread of Slint, not the Java UI thread): kind 0 =
     * tick, 1 = confirm, 2 = segment switch.
     */
    public static void haptic(final int kind) {
        final MainActivity a = instance;
        if (a == null) return;
        a.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                int c;
                if (kind == 1) {
                    c = Build.VERSION.SDK_INT >= 30 ? HapticFeedbackConstants.CONFIRM
                            : HapticFeedbackConstants.KEYBOARD_TAP;
                } else if (kind == 2) {
                    c = Build.VERSION.SDK_INT >= 34 ? HapticFeedbackConstants.SEGMENT_TICK
                            : HapticFeedbackConstants.CLOCK_TICK;
                } else {
                    c = HapticFeedbackConstants.CLOCK_TICK;
                }
                a.getWindow().getDecorView().performHapticFeedback(c);
            }
        });
    }

    @Override
    protected void onDestroy() {
        if (instance == this) instance = null;
        super.onDestroy();
    }

    private void publishNightMode() {
        int night = getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        setSystemDark(night == Configuration.UI_MODE_NIGHT_YES);
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        publishNightMode();
        publishDynamicColors();
    }

    /** Ask the user to turn Bluetooth on instead of failing silently later. */
    private void ensureBluetoothEnabled() {
        if (Build.VERSION.SDK_INT >= 31
                && checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT)
                        != PackageManager.PERMISSION_GRANTED) {
            return;
        }
        try {
            BluetoothManager bm = (BluetoothManager) getSystemService(Context.BLUETOOTH_SERVICE);
            BluetoothAdapter adapter = bm != null ? bm.getAdapter() : null;
            if (adapter != null && !adapter.isEnabled()) {
                startActivityForResult(new Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE), REQ_ENABLE_BT);
            }
        } catch (SecurityException e) {
            Log.w("StadiaHidConfig", "cannot request Bluetooth enable", e);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        updateBleAddress();
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        updateBleAddress();
        ensureBluetoothEnabled();
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        instance = this;
        try {
            setSystemLanguage(preferredLanguage());
            publishNightMode();
            publishDynamicColors();
        } catch (Throwable t) {
            Log.w("StadiaHidConfig", "language hint unavailable", t);
        }
        try {
            initBle();
        } catch (Throwable t) {
            android.util.Log.e("StadiaHidConfig", "btleplug init failed", t);
        }
        UsbHid.init(getApplicationContext());
        if (Build.VERSION.SDK_INT >= 31) {
            boolean scan = checkSelfPermission(Manifest.permission.BLUETOOTH_SCAN)
                    == PackageManager.PERMISSION_GRANTED;
            boolean connect = checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT)
                    == PackageManager.PERMISSION_GRANTED;
            if (!scan || !connect) {
                requestPermissions(new String[] {
                        Manifest.permission.BLUETOOTH_SCAN,
                        Manifest.permission.BLUETOOTH_CONNECT
                }, REQ_BLE);
            } else {
                ensureBluetoothEnabled();
            }
        } else if (checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION)
                != PackageManager.PERMISSION_GRANTED) {
            // Android 8..11: BLE scanning needs location permission.
            requestPermissions(new String[] {
                    Manifest.permission.ACCESS_FINE_LOCATION
            }, REQ_BLE);
        } else {
            ensureBluetoothEnabled();
        }
    }
}

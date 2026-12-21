package dev.stadia.hidconfig;

import android.Manifest;
import android.app.NativeActivity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.content.res.Resources;
import android.graphics.Color;
import android.graphics.Insets;
import android.location.LocationManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.LocaleList;
import android.provider.Settings;
import android.util.Log;
import android.view.HapticFeedbackConstants;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager;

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
    private static native void initJavaBridge(Class<?> usbHidClass);

    private static native void setBleAddress(String address);
    private static native void setSystemLanguage(String language);
    private static native void setSystemDark(boolean dark);

    private static native void setSystemInsets(float left, float top, float right, float bottom);

    private static native void setSystemAccents(int[] colors);
    private static native void setSavedPrefs(int theme, int accent, int language);

    private static volatile MainActivity instance;
    private volatile boolean bondedFound;
    private boolean userAskedPermission;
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
            bondedFound = false;
            for (BluetoothDevice device : adapter.getBondedDevices()) {
                String name = device.getName();
                if (name != null && name.startsWith("Stadia")) {
                    bondedFound = true;
                    setBleAddress(device.getAddress());
                    Log.i("StadiaHidConfig", "bonded controller: " + device.getAddress());
                    return;
                }
            }
            setBleAddress(""); // no bonded controller: clear the cached address
        } catch (Throwable e) {
            Log.w("StadiaHidConfig", "bonded controller lookup failed", e);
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

    private boolean hasBlePermissions() {
        if (Build.VERSION.SDK_INT >= 31) {
            return checkSelfPermission(Manifest.permission.BLUETOOTH_SCAN) == PackageManager.PERMISSION_GRANTED
                    && checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED;
        }
        return checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED;
    }

    private void requestBlePermissions() {
        if (Build.VERSION.SDK_INT >= 31) {
            requestPermissions(new String[] {
                    Manifest.permission.BLUETOOTH_SCAN,
                    Manifest.permission.BLUETOOTH_CONNECT
            }, REQ_BLE);
        } else {
            // Android 8..11: BLE scanning needs location permission.
            requestPermissions(new String[] { Manifest.permission.ACCESS_FINE_LOCATION }, REQ_BLE);
        }
    }

    private boolean locationServicesOn() {
        try {
            if (Build.VERSION.SDK_INT >= 28) {
                LocationManager lm = (LocationManager) getSystemService(Context.LOCATION_SERVICE);
                return lm == null || lm.isLocationEnabled();
            }
            return Settings.Secure.getInt(getContentResolver(), Settings.Secure.LOCATION_MODE,
                    Settings.Secure.LOCATION_MODE_OFF) != Settings.Secure.LOCATION_MODE_OFF;
        } catch (Throwable t) {
            return true;
        }
    }

    /**
     * Checked from Rust before any BLE call so a missing permission or a switched-off
     * radio becomes a readable message instead of a crash. Returns "ok", "no-ble",
     * "permission", "bt-off" or "location-off", and starts the matching system prompt.
     */
    public static String blePreflight() {
        final MainActivity a = instance;
        if (a == null) return "ok";
        try {
            if (!a.getPackageManager().hasSystemFeature(PackageManager.FEATURE_BLUETOOTH_LE)) {
                return "no-ble";
            }
            if (!a.hasBlePermissions()) {
                a.runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        a.userAskedPermission = true;
                        a.requestBlePermissions();
                    }
                });
                return "permission";
            }
            BluetoothManager bm = (BluetoothManager) a.getSystemService(Context.BLUETOOTH_SERVICE);
            BluetoothAdapter adapter = bm != null ? bm.getAdapter() : null;
            if (adapter == null) return "no-ble";
            if (!adapter.isEnabled()) {
                a.runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        a.ensureBluetoothEnabled();
                    }
                });
                return "bt-off";
            }
            // Android 8..11 only deliver scan results while location services are on;
            // a bonded controller connects by address and does not need a scan.
            if (Build.VERSION.SDK_INT < 31 && !a.bondedFound && !a.locationServicesOn()) {
                a.runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        try {
                            a.startActivity(new Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS));
                        } catch (Throwable ignored) {
                        }
                    }
                });
                return "location-off";
            }
        } catch (Throwable t) {
            Log.w("StadiaHidConfig", "BLE preflight failed", t);
        }
        return "ok";
    }

    private SharedPreferences prefs() {
        return getSharedPreferences("ui", Context.MODE_PRIVATE);
    }

    /** Persists a UI preference (theme, accent, lang); called from Rust. */
    public static void savePref(final String key, final int value) {
        MainActivity a = instance;
        if (a == null || key == null) return;
        try {
            a.prefs().edit().putInt(key, value).apply();
        } catch (Throwable t) {
            Log.w("StadiaHidConfig", "cannot save " + key, t);
        }
    }

    private void publishSavedPrefs() {
        SharedPreferences p = prefs();
        setSavedPrefs(p.getInt("theme", 0), p.getInt("accent", 0), p.getInt("lang", -1));
    }

    /** Local wall-clock time for log lines; called from Rust. */
    public static String timestamp() {
        return new java.text.SimpleDateFormat("HH:mm:ss", java.util.Locale.ROOT).format(new java.util.Date());
    }

    /** Copies text to the clipboard; Android 13+ shows its own confirmation. */
    public static void copyText(final String text) {
        final MainActivity a = instance;
        if (a == null || text == null) return;
        a.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    ClipboardManager cm = (ClipboardManager) a.getSystemService(Context.CLIPBOARD_SERVICE);
                    if (cm != null) cm.setPrimaryClip(ClipData.newPlainText("Stadia Plus log", text));
                } catch (Throwable t) {
                    Log.w("StadiaHidConfig", "clipboard unavailable", t);
                }
            }
        });
    }

    /** Opens a web page in the user's browser; called from Rust. */
    public static void openUrl(final String url) {
        final MainActivity a = instance;
        if (a == null || url == null) return;
        a.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent i = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
                    i.addCategory(Intent.CATEGORY_BROWSABLE);
                    a.startActivity(i);
                } catch (Throwable t) {
                    Log.w("StadiaHidConfig", "no app can open " + url, t);
                }
            }
        });
    }

    /** Ask the user to turn Bluetooth on instead of failing silently later. */
    private void ensureBluetoothEnabled() {
        if (Build.VERSION.SDK_INT >= 31
                && checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT)
                        != PackageManager.PERMISSION_GRANTED) {
            return;
        }
        if (isFinishing()) return;
        try {
            BluetoothManager bm = (BluetoothManager) getSystemService(Context.BLUETOOTH_SERVICE);
            BluetoothAdapter adapter = bm != null ? bm.getAdapter() : null;
            if (adapter != null && !adapter.isEnabled()) {
                startActivityForResult(new Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE), REQ_ENABLE_BT);
            }
        } catch (Throwable e) {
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
        if (requestCode == REQ_BLE && !hasBlePermissions()) {
            // Permanently denied: the system shows no dialog any more, so send the
            // user to the app settings, but only after they tapped a connect button.
            boolean canAsk = false;
            for (String p : permissions) {
                if (shouldShowRequestPermissionRationale(p)) canAsk = true;
            }
            if (userAskedPermission && !canAsk) {
                try {
                    startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            Uri.parse("package:" + getPackageName())));
                } catch (Throwable ignored) {
                }
            }
            userAskedPermission = false;
            return;
        }
        userAskedPermission = false;
        updateBleAddress();
        ensureBluetoothEnabled();
    }

    private void configureEdgeToEdge() {
        Window window = getWindow();
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false);
        } else {
            View decor = window.getDecorView();
            decor.setSystemUiVisibility(
                    decor.getSystemUiVisibility()
                            | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
        window.setStatusBarColor(Color.TRANSPARENT);
        window.setNavigationBarColor(Color.TRANSPARENT);
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams attributes = window.getAttributes();
            attributes.layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            window.setAttributes(attributes);
        }
        View content = findViewById(android.R.id.content);
        content.setOnApplyWindowInsetsListener(
                (view, insets) -> {
                    publishSystemInsets(insets);
                    return insets;
                });
        content.requestApplyInsets();
    }

    private void publishSystemInsets(WindowInsets insets) {
        float density = getResources().getDisplayMetrics().density;
        if (Build.VERSION.SDK_INT >= 30) {
            // Window metrics retain system bar and cutout insets consumed by the decor.
            Insets safeArea =
                    getWindowManager()
                            .getCurrentWindowMetrics()
                            .getWindowInsets()
                            .getInsetsIgnoringVisibility(
                                    WindowInsets.Type.systemBars()
                                            | WindowInsets.Type.displayCutout());
            setSystemInsets(
                    safeArea.left / density,
                    safeArea.top / density,
                    safeArea.right / density,
                    safeArea.bottom / density);
        } else {
            setSystemInsets(
                    insets.getStableInsetLeft() / density,
                    insets.getStableInsetTop() / density,
                    insets.getStableInsetRight() / density,
                    insets.getStableInsetBottom() / density);
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        configureEdgeToEdge();
        instance = this;
        try {
            setSystemLanguage(preferredLanguage());
            publishSavedPrefs();
            publishNightMode();
            publishDynamicColors();
        } catch (Throwable t) {
            Log.w("StadiaHidConfig", "language hint unavailable", t);
        }
        try {
            UsbHid.init(getApplicationContext());
        } catch (Throwable t) {
            Log.w("StadiaHidConfig", "USB init failed", t);
        }
        try {
            initJavaBridge(UsbHid.class);
        } catch (Throwable t) {
            Log.e("StadiaHidConfig", "JNI bridge init failed", t);
        }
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

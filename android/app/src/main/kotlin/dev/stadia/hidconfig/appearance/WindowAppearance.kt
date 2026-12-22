package dev.stadia.hidconfig.appearance

import android.app.Activity
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager

internal data class SafeArea(
    val left: Float,
    val top: Float,
    val right: Float,
    val bottom: Float,
)

internal class WindowAppearance(
    private val activity: Activity,
    private val publishSafeArea: (SafeArea) -> Unit,
    private val publishNightMode: (Boolean) -> Unit,
    private val publishAccents: (IntArray) -> Unit,
    private val publishFontScale: (Float) -> Unit,
) {
    private var themeMode = 0

    @Suppress("DEPRECATION") // Compatibility for Android 8–10 and pre-enforcement edge-to-edge.
    fun attach(initialTheme: Int) {
        val window = activity.window
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.setDecorFitsSystemWindows(false)
        } else {
            val decor = window.decorView
            decor.systemUiVisibility =
                decor.systemUiVisibility or View.SYSTEM_UI_FLAG_LAYOUT_STABLE or
                View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
        }
        if (Build.VERSION.SDK_INT < 35) {
            window.statusBarColor = Color.TRANSPARENT
            window.navigationBarColor = Color.TRANSPARENT
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            // Slint draws the surface behind the system buttons in three-button mode.
            window.isNavigationBarContrastEnforced = false
            window.isStatusBarContrastEnforced = false
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            // Vote for the panel's highest refresh rate at the current
            // resolution, like Compose does; without a vote a native
            // surface can be held at 60 Hz on a 120 Hz display.
            val display = activity.display
            val mode = display?.mode
            val fastest =
                display?.supportedModes
                    ?.filter { it.physicalWidth == mode?.physicalWidth && it.physicalHeight == mode?.physicalHeight }
                    ?.maxByOrNull { it.refreshRate }
            if (fastest != null && fastest.refreshRate > 60f) {
                window.attributes =
                    window.attributes.apply { preferredRefreshRate = fastest.refreshRate }
            }
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes =
                window.attributes.apply {
                    layoutInDisplayCutoutMode =
                        if (Build.VERSION.SDK_INT >= 35) {
                            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                        } else {
                            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
                        }
                }
        }
        activity.findViewById<View>(android.R.id.content).apply {
            setOnApplyWindowInsetsListener { _, insets ->
                safeArea(insets)?.let(publishSafeArea)
                insets
            }
            requestApplyInsets()
        }
        setThemeMode(initialTheme)
        // Publish night mode, accents and font scale before the first
        // frame so a light system does not flash the dark defaults.
        refresh()
    }

    fun detach() {
        activity.findViewById<View>(android.R.id.content).setOnApplyWindowInsetsListener(null)
    }

    fun setThemeMode(mode: Int) {
        themeMode = mode
        updateSystemBarIcons()
    }

    fun refresh() {
        safeArea(activity.window.decorView.rootWindowInsets)?.let(publishSafeArea)
        activity.findViewById<View>(android.R.id.content).requestApplyInsets()
        publishNightMode(systemDark())
        // Respect the system font size, clamped to what fixed-height
        // rows survive; Compose scales type the same way via sp.
        publishFontScale(activity.resources.configuration.fontScale.coerceIn(0.85f, 1.3f))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            // Light/dark pairs in the order read by Slint's Material theme.
            publishAccents(
                intArrayOf(
                    color(android.R.color.system_accent1_600),
                    color(android.R.color.system_accent1_200),
                    Color.WHITE,
                    color(android.R.color.system_accent1_800),
                    color(android.R.color.system_accent1_100),
                    color(android.R.color.system_accent1_700),
                    color(android.R.color.system_accent1_900),
                    color(android.R.color.system_accent1_100),
                    color(android.R.color.system_accent2_100),
                    color(android.R.color.system_accent2_700),
                    color(android.R.color.system_accent2_900),
                    color(android.R.color.system_accent2_100),
                ),
            )
        }
        updateSystemBarIcons()
    }

    @Suppress("DEPRECATION")
    private fun safeArea(insets: WindowInsets?): SafeArea? {
        val density = activity.resources.displayMetrics.density
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            // Window metrics still expose insets that NativeActivity's decor has consumed.
            val safe =
                activity.windowManager.currentWindowMetrics.windowInsets.getInsetsIgnoringVisibility(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout(),
                )
            return SafeArea(safe.left / density, safe.top / density, safe.right / density, safe.bottom / density)
        }
        // The content listener can receive already-consumed stable insets on Android 8–10.
        val rootInsets = activity.window.decorView.rootWindowInsets ?: insets ?: return null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            rootInsets.displayCutout?.let { cutout ->
                return SafeArea(
                    maxOf(rootInsets.stableInsetLeft, cutout.safeInsetLeft) / density,
                    maxOf(rootInsets.stableInsetTop, cutout.safeInsetTop) / density,
                    maxOf(rootInsets.stableInsetRight, cutout.safeInsetRight) / density,
                    maxOf(rootInsets.stableInsetBottom, cutout.safeInsetBottom) / density,
                )
            }
        }
        return SafeArea(
            rootInsets.stableInsetLeft / density,
            rootInsets.stableInsetTop / density,
            rootInsets.stableInsetRight / density,
            rootInsets.stableInsetBottom / density,
        )
    }

    private fun systemDark(): Boolean =
        activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

    @Suppress("DEPRECATION")
    private fun updateSystemBarIcons() {
        val light = themeMode == 1 || (themeMode == 0 && !systemDark())
        val window = activity.window
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val mask =
                WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance(if (light) mask else 0, mask)
        } else {
            val decor = window.decorView
            val mask = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
            decor.systemUiVisibility =
                (decor.systemUiVisibility and mask.inv()) or if (light) mask else 0
        }
    }

    private fun color(id: Int): Int = activity.resources.getColor(id, activity.theme)
}

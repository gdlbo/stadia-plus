package dev.stadia.hidconfig.appearance

import android.annotation.TargetApi
import android.app.Activity
import android.app.ActivityManager
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Color
import android.os.Build
import android.view.View
import android.view.WindowManager
import dev.stadia.hidconfig.R

internal class WindowAppearance(
    private val activity: Activity,
    private val publishNightMode: (Boolean) -> Unit,
    private val publishAccents: (IntArray) -> Unit,
    private val publishFontScale: (Float) -> Unit,
) {
    private var themeMode = 0
    private var taskDescriptionKey: Pair<String, Int>? = null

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
        setThemeMode(initialTheme)
        // Publish night mode, accents and font scale before the first
        // frame so a light system does not flash the dark defaults.
        refresh()
    }

    fun setThemeMode(mode: Int) {
        themeMode = mode
        updateTaskDescription()
    }

    // Recents header colour = theme.slint `surface` for the effective
    // theme; deduplicated, as setThemeMode/refresh both run on resume.
    private fun updateTaskDescription() {
        val dark = themeMode == 2 || (themeMode == 0 && systemDark())
        val color = if (dark) 0xFF111318.toInt() else 0xFFF5F6FA.toInt()
        val label = activity.getString(R.string.app_name)
        val key = label to color
        if (taskDescriptionKey == key) return
        taskDescriptionKey = key
        activity.setTaskDescription(taskDescription(label, color))
    }

    private fun taskDescription(
        label: String,
        color: Int,
    ): ActivityManager.TaskDescription =
        when {
            // Constructors are deprecated from API 33 in favour of Builder.
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ->
                taskDescriptionWithBuilder(label, color)
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.P ->
                taskDescriptionWithIcon(label, color)
            else -> taskDescriptionLegacy(label, color)
        }

    @TargetApi(Build.VERSION_CODES.TIRAMISU)
    private fun taskDescriptionWithBuilder(
        label: String,
        color: Int,
    ): ActivityManager.TaskDescription =
        ActivityManager.TaskDescription
            .Builder()
            .setLabel(label)
            .setIcon(R.mipmap.ic_launcher)
            .setPrimaryColor(color)
            .setBackgroundColor(color)
            .build()

    @Suppress("DEPRECATION") // Not deprecated on the API 28-32 this branch runs on.
    @TargetApi(Build.VERSION_CODES.P)
    private fun taskDescriptionWithIcon(
        label: String,
        color: Int,
    ): ActivityManager.TaskDescription =
        ActivityManager.TaskDescription(label, R.mipmap.ic_launcher, color)

    @Suppress("DEPRECATION") // Bitmap-icon constructor is the only colour variant below API 28.
    private fun taskDescriptionLegacy(
        label: String,
        color: Int,
    ): ActivityManager.TaskDescription =
        ActivityManager.TaskDescription(label, null as Bitmap?, color)

    /**
     * Re-reads night mode, Monet palette, font scale, insets and
     * refresh rate and pushes them to the running UI. Nothing is
     * cached across calls except theme mode and the dedup key.
     */
    fun refresh() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            // Vote for the panel's highest refresh rate at the current
            // resolution; without a vote a native surface can be held
            // at 60 Hz on a 120 Hz display. Re-checked here, not only
            // in attach(), as folding/display moves change the panel.
            val display = activity.display
            val mode = display?.mode
            val fastest =
                display
                    ?.supportedModes
                    ?.filter { it.physicalWidth == mode?.physicalWidth && it.physicalHeight == mode?.physicalHeight }
                    ?.maxByOrNull { it.refreshRate }
            val window = activity.window
            if (fastest != null &&
                fastest.refreshRate > 60f &&
                window.attributes.preferredRefreshRate != fastest.refreshRate
            ) {
                window.attributes =
                    window.attributes.apply { preferredRefreshRate = fastest.refreshRate }
            }
        }
        publishNightMode(systemDark())
        // System font size, raised now that list rows grow with min-height.
        publishFontScale(
            activity.resources.configuration.fontScale
                .coerceIn(0.85f, 1.75f),
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            // Material You palette in the order theme.slint reads it:
            // accent pairs, then neutral1/neutral2 ramps. Android tone
            // N maps to HCT tone 100 - N / 10 (_50 is tone 95).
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
                    // Secondary (accent2 tone 40 light / tone 80 dark).
                    color(android.R.color.system_accent2_600),
                    color(android.R.color.system_accent2_200),
                    // neutral1, tones 100 down to 0.
                    color(android.R.color.system_neutral1_0),
                    color(android.R.color.system_neutral1_10),
                    color(android.R.color.system_neutral1_50),
                    color(android.R.color.system_neutral1_100),
                    color(android.R.color.system_neutral1_200),
                    color(android.R.color.system_neutral1_300),
                    color(android.R.color.system_neutral1_400),
                    color(android.R.color.system_neutral1_500),
                    color(android.R.color.system_neutral1_600),
                    color(android.R.color.system_neutral1_700),
                    color(android.R.color.system_neutral1_800),
                    color(android.R.color.system_neutral1_900),
                    color(android.R.color.system_neutral1_1000),
                    // neutral2 (neutral variant), tones 100 down to 0.
                    color(android.R.color.system_neutral2_0),
                    color(android.R.color.system_neutral2_10),
                    color(android.R.color.system_neutral2_50),
                    color(android.R.color.system_neutral2_100),
                    color(android.R.color.system_neutral2_200),
                    color(android.R.color.system_neutral2_300),
                    color(android.R.color.system_neutral2_400),
                    color(android.R.color.system_neutral2_500),
                    color(android.R.color.system_neutral2_600),
                    color(android.R.color.system_neutral2_700),
                    color(android.R.color.system_neutral2_800),
                    color(android.R.color.system_neutral2_900),
                    color(android.R.color.system_neutral2_1000),
                ),
            )
        }
        updateTaskDescription()
    }

    private fun systemDark(): Boolean =
        activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

    private fun color(id: Int): Int = activity.resources.getColor(id, activity.theme)
}

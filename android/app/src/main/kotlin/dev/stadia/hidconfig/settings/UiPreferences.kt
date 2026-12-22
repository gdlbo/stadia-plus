package dev.stadia.hidconfig.settings

import android.content.Context
import android.os.Build
import android.util.Log

internal data class SavedUiPreferences(
    val theme: Int,
    val accent: Int,
    val language: Int,
)

/** Retains the same preference file and value encoding as the Java bridge. */
internal class UiPreferences(
    context: Context,
) {
    private val preferences = context.applicationContext.getSharedPreferences("ui", Context.MODE_PRIVATE)

    fun read(): SavedUiPreferences =
        SavedUiPreferences(
            theme = read("theme", 0..2, 0),
            accent = resolveAccent(),
            language = read("lang", AppLanguage.AUTO..AppLanguage.CHINESE, AppLanguage.AUTO),
        )

    fun save(
        key: String,
        value: Int,
    ) {
        val range =
            when (key) {
                "theme" -> 0..2
                "accent" -> 0..1
                "lang" -> AppLanguage.AUTO..AppLanguage.CHINESE
                else -> return
            }
        if (value !in range) return
        val editor = preferences.edit().putInt(key, value)
        // An explicit accent save is a real choice; mark the Monet
        // default migration done so it can never overwrite it.
        if (key == "accent") editor.putBoolean(ACCENT_MONET_DEFAULT_MIGRATED, true)
        editor.apply()
    }

    /**
     * Accent source: 0 = Stadia theme, 1 = Monet/dynamic color.
     * Dynamic color is the default on Android 12+ (API 31+, where the
     * system palette exists); below that the Stadia theme is used and
     * no choice was ever offered (the settings segment only showed
     * when dynamic color was available).
     *
     * One-time migration, guarded by [ACCENT_MONET_DEFAULT_MIGRATED]:
     * installs predating the Monet default may hold accent=0 without
     * the user ever choosing it (a written default is indistinguishable
     * from an explicit Stadia tap — there is no marker in old data).
     * On the first API 31+ run such a 0 (or a missing/invalid value)
     * is migrated to Monet; an explicit System choice (1) is kept.
     * The tradeoff: a user who explicitly picked Stadia before this
     * migration is switched to Monet once. That is accepted because
     * the accent picker is being removed from the UI, so the product
     * default is meant to apply to existing installs too, and there
     * would be no way back either way. After the marker is set, the
     * stored value is always respected as-is.
     *
     * Below API 31 nothing is written and no marker is set, so an OS
     * upgrade to Android 12+ still gets the migration (and Monet).
     */
    private fun resolveAccent(): Int {
        val stored =
            try {
                if (preferences.contains("accent")) {
                    preferences.getInt("accent", 0).takeIf { it in 0..1 }
                } else {
                    null
                }
            } catch (error: ClassCastException) {
                Log.w("StadiaPreferences", "Invalid type for accent", error)
                null
            }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return stored ?: 0
        val migrated =
            try {
                preferences.getBoolean(ACCENT_MONET_DEFAULT_MIGRATED, false)
            } catch (error: ClassCastException) {
                Log.w("StadiaPreferences", "Invalid type for $ACCENT_MONET_DEFAULT_MIGRATED", error)
                false
            }
        if (migrated) return stored ?: 1
        // First API 31+ run: Monet either way — stored 1 was an
        // explicit System choice, anything else migrates to it.
        preferences.edit()
            .putInt("accent", 1)
            .putBoolean(ACCENT_MONET_DEFAULT_MIGRATED, true)
            .apply()
        return 1
    }

    private companion object {
        const val ACCENT_MONET_DEFAULT_MIGRATED = "accent_monet_default_migrated"
    }

    /**
     * Whether the language choice has been synced with the system
     * per-app language setting (Android 13+). Distinguishes "empty
     * system list because the user picked Auto" from "empty because
     * this install predates the sync and still needs migration".
     */
    fun languageSystemSynced(): Boolean =
        try {
            preferences.getBoolean("lang_system_synced", false)
        } catch (error: ClassCastException) {
            Log.w("StadiaPreferences", "Invalid type for lang_system_synced", error)
            false
        }

    /**
     * Stores the language choice, committed synchronously: writing the
     * system setting delivers a configuration change (and the process
     * may be killed while backgrounded), and whoever resolves the
     * choice next must already see the mirror and the sync marker.
     * A null [systemSynced] leaves the marker untouched (below
     * Android 13 there is nothing to sync with yet).
     */
    fun saveLanguage(
        value: Int,
        systemSynced: Boolean?,
    ) {
        if (value !in AppLanguage.AUTO..AppLanguage.CHINESE) return
        val editor = preferences.edit().putInt("lang", value)
        if (systemSynced != null) editor.putBoolean("lang_system_synced", systemSynced)
        editor.commit()
    }

    private fun read(
        key: String,
        range: IntRange,
        default: Int,
    ): Int =
        try {
            preferences.getInt(key, default).takeIf { it in range } ?: default
        } catch (error: ClassCastException) {
            Log.w("StadiaPreferences", "Invalid type for $key", error)
            default
        }
}

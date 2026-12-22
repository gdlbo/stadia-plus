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
     * Accent: 0 = Stadia theme, 1 = Monet (default on API 31+, where
     * the system palette exists; Stadia below that).
     *
     * One-time migration: pre-Monet-default installs may hold
     * accent=0 without the user choosing it (a written default is
     * indistinguishable from an explicit tap), so on the first
     * API 31+ run anything but an explicit 1 migrates to Monet —
     * including a deliberate Stadia pick, accepted since the accent
     * picker is gone. Below API 31 no marker is set, so an OS
     * upgrade still gets the migration.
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
        val migrated = readBoolean(ACCENT_MONET_DEFAULT_MIGRATED)
        if (migrated) return stored ?: 1
        preferences.edit()
            .putInt("accent", 1)
            .putBoolean(ACCENT_MONET_DEFAULT_MIGRATED, true)
            .apply()
        return 1
    }

    private companion object {
        const val ACCENT_MONET_DEFAULT_MIGRATED = "accent_monet_default_migrated"
    }

    // Distinguishes "empty system list = Auto picked" from "empty =
    // install predates the sync and still needs migration".
    fun languageSystemSynced(): Boolean = readBoolean("lang_system_synced")

    // Committed synchronously: the system write that follows (or a
    // process kill) must not leave a stale mirror/marker behind.
    // Null [systemSynced] leaves the marker untouched (pre-13).
    fun saveLanguage(
        value: Int,
        systemSynced: Boolean?,
    ) {
        if (value !in AppLanguage.AUTO..AppLanguage.CHINESE) return
        val editor = preferences.edit().putInt("lang", value)
        if (systemSynced != null) editor.putBoolean("lang_system_synced", systemSynced)
        editor.commit()
    }

    private fun readBoolean(key: String): Boolean =
        try {
            preferences.getBoolean(key, false)
        } catch (error: ClassCastException) {
            Log.w("StadiaPreferences", "Invalid type for $key", error)
            false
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

package dev.stadia.hidconfig.settings

import android.content.Context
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
            accent = read("accent", 0..1, 0),
            language = read("lang", -1..1, -1),
        )

    fun save(
        key: String,
        value: Int,
    ) {
        val range =
            when (key) {
                "theme" -> 0..2
                "accent" -> 0..1
                "lang" -> -1..1
                else -> return
            }
        if (value in range) preferences.edit().putInt(key, value).apply()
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
     * system setting recreates the activity (and may kill the process),
     * and the recreated instance must already see the mirror and the
     * sync marker. A null [systemSynced] leaves the marker untouched
     * (below Android 13 there is nothing to sync with yet).
     */
    fun saveLanguage(
        value: Int,
        systemSynced: Boolean?,
    ) {
        if (value !in -1..1) return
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

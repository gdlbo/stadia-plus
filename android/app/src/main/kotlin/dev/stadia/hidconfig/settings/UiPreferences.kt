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

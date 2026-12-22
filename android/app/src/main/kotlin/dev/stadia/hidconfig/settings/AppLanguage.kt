package dev.stadia.hidconfig.settings

import android.annotation.TargetApi
import android.app.LocaleManager
import android.content.Context
import android.content.res.Resources
import android.os.Build
import android.os.LocaleList
import android.util.Log

/**
 * Keeps the in-app language choice in sync with the system per-app
 * language picker (Android 13+, [LocaleManager]).
 *
 * Encoding everywhere: -1 Auto, 0 English, 1 Russian, 2 Chinese
 * (zh-CN). On Android 13+ the system setting is the source of truth
 * (empty list = Auto); the `lang` preference is a mirror for the
 * native UI and the one-time migration source for older installs.
 * Below Android 13 the preference alone decides.
 *
 * `locale|layoutDirection` are in configChanges: writing the system
 * setting must not recreate the NativeActivity (see manifest); the
 * running UI applies the translation itself.
 */
internal object AppLanguage {
    const val AUTO = -1
    const val ENGLISH = 0
    const val RUSSIAN = 1
    const val CHINESE = 2

    // Effective choice for the native UI; migrates a pre-sync in-app
    // choice into the system setting, mirrors system changes back.
    fun resolveAtStartup(
        context: Context,
        preferences: UiPreferences,
    ): Int {
        val saved = preferences.read().language
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return saved
        return try {
            val systemTag = LocaleManagerBridge.applicationLanguageTag(context)
            when {
                systemTag != null -> {
                    // System choice wins; an unsupported tag (only via
                    // adb/restore) shows as Auto until overwritten.
                    val choice = choiceForTag(systemTag)
                    if (saved != choice || !preferences.languageSystemSynced()) {
                        preferences.saveLanguage(choice, systemSynced = true)
                    }
                    choice
                }
                !preferences.languageSystemSynced() -> {
                    // First synced run: migrate the old choice. Marker
                    // and mirror commit before the system write, so
                    // its configuration change cannot loop.
                    preferences.saveLanguage(saved, systemSynced = true)
                    if (saved != AUTO) {
                        LocaleManagerBridge.setApplicationLanguage(context, tagForChoice(saved))
                    }
                    saved
                }
                else -> {
                    // Synced before, empty list: Auto picked in system settings.
                    if (saved != AUTO) preferences.saveLanguage(AUTO, systemSynced = true)
                    AUTO
                }
            }
        } catch (error: RuntimeException) {
            Log.w("StadiaLanguage", "Cannot read system app language", error)
            saved
        }
    }

    // Writes an in-app choice to the system setting (Android 13+).
    // No-op if already set, so re-tapping does not churn a
    // configuration change; MainActivity ignores our write's echo.
    fun applyChoice(
        context: Context,
        choice: Int,
    ) {
        if (choice !in AUTO..CHINESE) return
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        try {
            if (LocaleManagerBridge.applicationLanguageTag(context) != tagForChoice(choice)) {
                LocaleManagerBridge.setApplicationLanguage(context, tagForChoice(choice))
            }
        } catch (error: RuntimeException) {
            Log.w("StadiaLanguage", "Cannot set system app language", error)
        }
    }

    // Device language subtag, ignoring the per-app override (activity
    // resources already reflect it, so they cannot resolve Auto).
    // Native side treats "zh" as the bundled zh-CN translation.
    fun systemLanguage(context: Context): String {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            try {
                LocaleManagerBridge.systemLanguage(context)?.let { return it }
            } catch (error: RuntimeException) {
                Log.w("StadiaLanguage", "Cannot read system language", error)
            }
        }
        return Resources.getSystem().configuration.locales.get(0)?.language ?: "en"
    }

    private fun choiceForTag(tag: String): Int =
        when (tag.substringBefore('-').lowercase()) {
            "en" -> ENGLISH
            "ru" -> RUSSIAN
            // Only Simplified Chinese is bundled.
            "zh" -> CHINESE
            else -> AUTO
        }

    private fun tagForChoice(choice: Int): String? =
        when (choice) {
            ENGLISH -> "en"
            RUSSIAN -> "ru"
            CHINESE -> "zh-CN"
            else -> null
        }
}

/** LocaleManager exists only on Android 13+; callers guard on SDK level. */
@TargetApi(Build.VERSION_CODES.TIRAMISU)
private object LocaleManagerBridge {
    private fun manager(context: Context): LocaleManager? =
        context.applicationContext.getSystemService(LocaleManager::class.java)

    // Full BCP 47 tag of the first application locale, or null for
    // Auto. Full tag, not subtag: "zh" would never equal "zh-CN"
    // and every re-tap would rewrite the system setting.
    fun applicationLanguageTag(context: Context): String? {
        val locales = manager(context)?.applicationLocales ?: return null
        if (locales.isEmpty) return null
        return locales.get(0)?.toLanguageTag()
    }

    fun setApplicationLanguage(
        context: Context,
        tag: String?,
    ) {
        val locales = tag?.let(LocaleList::forLanguageTags) ?: LocaleList.getEmptyLocaleList()
        manager(context)?.setApplicationLocales(locales)
    }

    fun systemLanguage(context: Context): String? {
        val locales = manager(context)?.systemLocales ?: return null
        if (locales.isEmpty) return null
        return locales.get(0)?.language
    }
}

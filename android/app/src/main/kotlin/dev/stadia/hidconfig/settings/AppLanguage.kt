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
 * Choice encoding everywhere (preference, Rust bridge, UI):
 * -1 = Auto (follow the system), 0 = English, 1 = Russian,
 * 2 = Chinese (zh-CN).
 *
 * On Android 13+ the system setting is the source of truth: an empty
 * application locale list means Auto, otherwise the first locale wins.
 * The `lang` preference is only a mirror for the native UI, plus the
 * one-time migration source for installs that chose a language in-app
 * before this sync existed. Below Android 13 there is no system picker,
 * so the preference alone decides.
 *
 * The activity declares `locale|layoutDirection` in configChanges:
 * writing the system setting must not recreate the NativeActivity
 * (recreation re-enters android_main/Slint init in the same process
 * and broke language switching on hardware). The native UI applies
 * the translation itself — instantly for in-app picks, and via
 * NativeBridge.pushLanguageChoice when MainActivity sees the
 * configuration change from an external (system Settings) change.
 */
internal object AppLanguage {
    const val AUTO = -1
    const val ENGLISH = 0
    const val RUSSIAN = 1
    const val CHINESE = 2

    /**
     * Resolves the effective choice at startup, migrating a pre-sync
     * in-app choice into the system setting on first run and mirroring
     * a system-picker change back into the preference afterwards.
     * Returns the choice to hand to the native UI.
     */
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
                    // Explicit system choice wins. An unsupported tag
                    // (the picker only offers en/ru/zh-CN, so this
                    // needs adb or a restore) is shown as Auto; picking
                    // a language in-app overwrites it, Auto clears it.
                    val choice = choiceForTag(systemTag)
                    if (saved != choice || !preferences.languageSystemSynced()) {
                        preferences.saveLanguage(choice, systemSynced = true)
                    }
                    choice
                }
                !preferences.languageSystemSynced() -> {
                    // First run with the sync: migrate the old in-app
                    // choice. Marker and mirror are committed before
                    // writing the system setting, so the configuration
                    // change that write triggers reads the explicit
                    // locale back and cannot loop. Auto stays an empty
                    // list and needs no write.
                    preferences.saveLanguage(saved, systemSynced = true)
                    if (saved != AUTO) {
                        LocaleManagerBridge.setApplicationLanguage(context, saved)
                    }
                    saved
                }
                else -> {
                    // Synced before and the list is empty: the user
                    // picked Auto (system default) in system settings.
                    if (saved != AUTO) preferences.saveLanguage(AUTO, systemSynced = true)
                    AUTO
                }
            }
        } catch (error: RuntimeException) {
            Log.w("StadiaLanguage", "Cannot read system app language", error)
            saved
        }
    }

    /**
     * Writes an in-app choice to the system setting. No-op below
     * Android 13 and when the system already holds this exact locale
     * tag, so re-tapping the current language does not churn a
     * configuration change. A real change is delivered to the running
     * activity as onConfigurationChanged (locale is in configChanges,
     * so no recreation); MainActivity recognises it as our own write
     * and does not push it back into the native UI.
     */
    fun applyChoice(
        context: Context,
        choice: Int,
    ) {
        if (choice !in AUTO..CHINESE) return
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        try {
            if (LocaleManagerBridge.applicationLanguageTag(context) != tagForChoice(choice)) {
                LocaleManagerBridge.setApplicationLanguage(context, choice)
            }
        } catch (error: RuntimeException) {
            Log.w("StadiaLanguage", "Cannot set system app language", error)
        }
    }

    /**
     * The device language subtag ("en", "ru", "zh"), ignoring any
     * per-app override. The activity resources already reflect the
     * per-app locale, so they cannot be used to resolve Auto. The
     * native side treats "zh" as the bundled zh-CN translation.
     */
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

    /** Maps a BCP 47 tag ("en", "ru-RU", "zh-CN", ...) to a choice. */
    private fun choiceForTag(tag: String): Int =
        when (tag.substringBefore('-').lowercase()) {
            "en" -> ENGLISH
            "ru" -> RUSSIAN
            // Only Simplified Chinese is bundled; any zh-* system
            // choice resolves to it.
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

    /**
     * First application locale's full BCP 47 tag ("en", "zh-CN"), or
     * null when the list is empty (Auto). The full tag matters:
     * comparing only the language subtag against "zh-CN" would never
     * match and every re-tap would rewrite the system setting.
     */
    fun applicationLanguageTag(context: Context): String? {
        val locales = manager(context)?.applicationLocales ?: return null
        if (locales.isEmpty) return null
        return locales.get(0)?.toLanguageTag()
    }

    fun setApplicationLanguage(
        context: Context,
        choice: Int,
    ) {
        val locales =
            when (choice) {
                AppLanguage.ENGLISH -> LocaleList.forLanguageTags("en")
                AppLanguage.RUSSIAN -> LocaleList.forLanguageTags("ru")
                AppLanguage.CHINESE -> LocaleList.forLanguageTags("zh-CN")
                else -> LocaleList.getEmptyLocaleList()
            }
        manager(context)?.setApplicationLocales(locales)
    }

    fun systemLanguage(context: Context): String? {
        val locales = manager(context)?.systemLocales ?: return null
        if (locales.isEmpty) return null
        return locales.get(0)?.language
    }
}

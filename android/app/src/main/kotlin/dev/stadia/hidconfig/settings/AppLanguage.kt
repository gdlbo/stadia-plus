package dev.stadia.hidconfig.settings

import android.annotation.TargetApi
import android.app.LocaleManager
import android.content.Context
import android.content.res.Resources
import android.os.Build
import android.os.LocaleList
import android.os.SystemClock
import android.util.Log

/**
 * In-app language choice, synced with the system per-app language
 * picker (Android 13+, [LocaleManager]).
 *
 * Encoding everywhere: 0 English, 1 Russian, 2 Chinese (zh-CN);
 * -1 in the `lang` preference means no choice stored yet (first
 * start, or the removed Auto option). The first resolve stores the
 * device language as a regular choice; after that the choice only
 * changes when the user picks another language, in-app or in the
 * system picker. Below Android 13 the preference alone decides.
 *
 * `locale|layoutDirection` are in configChanges: writing the system
 * setting must not recreate the NativeActivity (see manifest); the
 * running UI applies the translation itself.
 */
internal object AppLanguage {
    const val UNSET = -1
    const val ENGLISH = 0
    const val RUSSIAN = 1
    const val CHINESE = 2

    // A LocaleManager write is not visible to applicationLocales
    // right away, and the configuration change it triggers can be
    // handled while the old value (or an empty list) still reads
    // back. Until the write lands or this window expires, resolve
    // trusts the pick instead of mirroring the stale system value
    // over it, which used to snap the UI back to the old language.
    @Volatile
    private var pendingChoice = UNSET

    @Volatile
    private var pendingUntilMs = 0L

    @Synchronized
    fun noteInAppChoice(choice: Int) {
        if (choice !in ENGLISH..CHINESE) return
        // Deadline first: a concurrent resolve must never see the new
        // choice paired with a stale expired deadline.
        pendingUntilMs = SystemClock.uptimeMillis() + PENDING_WINDOW_MS
        pendingChoice = choice
    }

    // Effective choice for the native UI. An explicit system-picker
    // language wins; an empty or unsupported system list never
    // overrides the stored choice, it is rewritten from it.
    @Synchronized
    fun resolve(
        context: Context,
        preferences: UiPreferences,
    ): Int {
        val saved = preferences.read().language
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            if (saved in ENGLISH..CHINESE) return saved
            val derived = systemChoice(context)
            preferences.saveLanguage(derived, systemSynced = null)
            return derived
        }
        return try {
            val systemTag = LocaleManagerBridge.applicationLanguageTag(context)
            val pending = pendingChoice
            if (pending in ENGLISH..CHINESE) {
                when {
                    // The write landed (tag may carry a region the
                    // stored tag does not, e.g. ru-RU for ru).
                    choiceForTag(systemTag ?: "") == pending -> pendingChoice = UNSET
                    SystemClock.uptimeMillis() < pendingUntilMs -> return pending
                    saved == pending -> {
                        noteInAppChoice(pending)
                        LocaleManagerBridge.setApplicationLanguage(context, tagForChoice(pending))
                        return pending
                    }
                    else -> pendingChoice = UNSET
                }
            }
            val systemChoice = systemTag?.let(::choiceForTag)
            if (systemChoice != null) {
                if (saved != systemChoice || !preferences.languageSystemSynced()) {
                    preferences.saveLanguage(systemChoice, systemSynced = true)
                }
                systemChoice
            } else {
                // First start, legacy Auto, system default picked in
                // the picker, or an unsupported tag (adb/restore):
                // the stored choice, or the device language on first
                // start, becomes the explicit system setting. The
                // mirror commits before the write, and the pending
                // guard covers its propagation.
                val choice = if (saved in ENGLISH..CHINESE) saved else systemChoice(context)
                preferences.saveLanguage(choice, systemSynced = true)
                noteInAppChoice(choice)
                LocaleManagerBridge.setApplicationLanguage(context, tagForChoice(choice))
                choice
            }
        } catch (error: RuntimeException) {
            Log.w("StadiaLanguage", "Cannot read system app language", error)
            if (saved in ENGLISH..CHINESE) saved else systemChoice(context)
        }
    }

    // Writes an in-app choice to the system setting (Android 13+).
    // No-op if already set, so re-tapping does not churn a
    // configuration change.
    fun applyChoice(
        context: Context,
        choice: Int,
    ) {
        if (choice !in ENGLISH..CHINESE) return
        noteInAppChoice(choice)
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        try {
            if (choiceForTag(LocaleManagerBridge.applicationLanguageTag(context) ?: "") != choice) {
                LocaleManagerBridge.setApplicationLanguage(context, tagForChoice(choice))
            }
        } catch (error: RuntimeException) {
            Log.w("StadiaLanguage", "Cannot set system app language", error)
        }
    }

    // Device language as a choice, ignoring the per-app override
    // (activity resources already reflect it). Unsupported device
    // languages fall back to English; "zh" is the bundled zh-CN.
    private fun systemChoice(context: Context): Int {
        var language: String? = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            try {
                language = LocaleManagerBridge.systemLanguage(context)
            } catch (error: RuntimeException) {
                Log.w("StadiaLanguage", "Cannot read system language", error)
            }
        }
        if (language == null) {
            language =
                Resources
                    .getSystem()
                    .configuration.locales
                    .get(0)
                    ?.language
        }
        return when (language?.lowercase()) {
            "ru" -> RUSSIAN
            "zh" -> CHINESE
            else -> ENGLISH
        }
    }

    private fun choiceForTag(tag: String): Int? =
        when (tag.substringBefore('-').lowercase()) {
            "en" -> ENGLISH
            "ru" -> RUSSIAN
            // Only Simplified Chinese is bundled.
            "zh" -> CHINESE
            else -> null
        }

    private fun tagForChoice(choice: Int): String =
        when (choice) {
            RUSSIAN -> "ru"
            CHINESE -> "zh-CN"
            else -> "en"
        }

    private const val PENDING_WINDOW_MS = 30_000L
}

/** LocaleManager exists only on Android 13+; callers guard on SDK level. */
@TargetApi(Build.VERSION_CODES.TIRAMISU)
private object LocaleManagerBridge {
    private fun manager(context: Context): LocaleManager? = context.applicationContext.getSystemService(LocaleManager::class.java)

    // Full BCP 47 tag of the first application locale, or null when
    // the system default is selected. Full tag, not subtag: "zh"
    // would never equal "zh-CN" and every resolve would rewrite
    // the system setting.
    fun applicationLanguageTag(context: Context): String? {
        val locales = manager(context)?.applicationLocales ?: return null
        if (locales.isEmpty) return null
        return locales.get(0)?.toLanguageTag()
    }

    fun setApplicationLanguage(
        context: Context,
        tag: String,
    ) {
        manager(context)?.setApplicationLocales(LocaleList.forLanguageTags(tag))
    }

    fun systemLanguage(context: Context): String? {
        val locales = manager(context)?.systemLocales ?: return null
        if (locales.isEmpty) return null
        return locales.get(0)?.language
    }
}

package com.wallgen.live

import android.content.Context

/**
 * Выбор шаблона и его TOML-рецепт.
 *
 * Шаблоны лежат в assets/templates (файлы .toml) — те же, что и в десктопной версии.
 */
object RecipeStore {
    private const val PREFS = "wallgen"
    private const val KEY_TEMPLATE = "template"
    private const val KEY_AUDIO = "audio_enabled"

    fun templates(context: Context): List<Pair<String, String>> {
        val assets = context.assets.list("templates") ?: return emptyList()
        return assets
            .filter { it.endsWith(".toml") }
            .sorted()
            .map { file ->
                val slug = file.removeSuffix(".toml")
                val name = readTemplateMeta(context, file) ?: slug
                slug to name
            }
    }

    private fun readTemplateMeta(context: Context, file: String): String? {
        val text = runCatching {
            context.assets.open("templates/$file").bufferedReader().use { it.readText() }
        }.getOrNull() ?: return null
        return text.lineSequence()
            .firstOrNull { it.startsWith("name = ") }
            ?.removePrefix("name = ")
            ?.trim('"')
    }

    fun selected(context: Context): String {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val saved = prefs.getString(KEY_TEMPLATE, null)
        return saved ?: templates(context).firstOrNull()?.first ?: "ribbon-silk"
    }

    fun select(context: Context, slug: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit().putString(KEY_TEMPLATE, slug).apply()
    }

    fun audioEnabled(context: Context): Boolean =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .getBoolean(KEY_AUDIO, true)

    fun setAudioEnabled(context: Context, enabled: Boolean) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit().putBoolean(KEY_AUDIO, enabled).apply()
    }

    /** Прочитать TOML выбранного шаблона и подставить разрешение экрана. */
    fun recipeToml(context: Context, width: Int, height: Int): String {
        val slug = selected(context)
        val base = runCatching {
            context.assets.open("templates/$slug.toml")
                .bufferedReader().use { it.readText() }
        }.getOrElse {
            // запасной вариант: минимальный валидный рецепт
            """
            [generator]
            kind = "ribbon"
            variant = 0
            seed = 42

            [colors]
            palette = "monty"

            [output]
            width = $width
            height = $height
            format = "png"
            """.trimIndent()
        }

        // подменяем размер и включаем анимацию
        val withSize = base
            .replace(Regex("(?m)^width\\s*=\\s*\\d+"), "width = $width")
            .replace(Regex("(?m)^height\\s*=\\s*\\d+"), "height = $height")

        val audioOn = audioEnabled(context)
        return if (audioOn) withSize else withSize.replace(
            Regex("(?m)^enabled\\s*=\\s*true\\s*$"),
            "enabled = false"
        )
    }
}

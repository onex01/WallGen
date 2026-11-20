package com.wallgen.live

import android.content.Context
import org.json.JSONObject

/** Хранилище настроек: рецепт, выбранный шаблон, режим звука. */
object WallStore {
    private const val PREFS = "wallgen"
    private const val KEY_RECIPE = "recipe_json"
    private const val KEY_TEMPLATE = "template"
    private const val KEY_AUDIO = "audio_enabled"
    private const val KEY_SAVED_AT = "saved_at"

    fun recipe(context: Context): WallRecipe {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val raw = prefs.getString(KEY_RECIPE, null)
        if (raw != null) {
            runCatching { return WallRecipe.fromJson(JSONObject(raw)) }
        }
        // по умолчанию — первый шаблон каталога
        return Catalog.templates(context).firstOrNull()?.recipe ?: WallRecipe()
    }

    fun recipeFor(context: Context, width: Int, height: Int, audio: Boolean): String =
        recipe(context).toToml(width, height, audio)

    fun save(context: Context, recipe: WallRecipe, templateSlug: String?) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val o = JSONObject().apply {
            put("generator", recipe.generator)
            put("variant", recipe.variant)
            put("seed", recipe.seed)
            put("scale", recipe.scale.toDouble())
            put("warp", recipe.warp.toDouble())
            put("detail", recipe.detail.toDouble())
            put("contrast", recipe.contrast.toDouble())
            put("bands", recipe.bands.toDouble())
            put("gloss", recipe.gloss.toDouble())
            put("palette", recipe.palette)
            put("custom", recipe.customColors)
            put("reverse", recipe.reverse)
            put("noise", recipe.noise.toDouble())
            put("blur", recipe.blur.toDouble())
            put("vignette", recipe.vignette.toDouble())
            put("bloom", recipe.bloom.toDouble())
            put("chromatic", recipe.chromatic.toDouble())
            put("saturation", recipe.saturation.toDouble())
            put("brightness", recipe.brightness.toDouble())
            put("speed", recipe.speed.toDouble())
            put("fps_active", recipe.fpsActive)
            put("fps_powersave", recipe.fpsPowersave)
        }
        val editor = prefs.edit().putString(KEY_RECIPE, o.toString())
        if (templateSlug != null) editor.putString(KEY_TEMPLATE, templateSlug)
        editor.putLong(KEY_SAVED_AT, System.currentTimeMillis())
        editor.apply()
    }

    fun template(context: Context): String? =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .getString(KEY_TEMPLATE, null)

    fun audioEnabled(context: Context): Boolean =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .getBoolean(KEY_AUDIO, false)

    fun setAudioEnabled(context: Context, enabled: Boolean) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit().putBoolean(KEY_AUDIO, enabled).apply()
    }

    /** Сообщить запущенным обоям, что настройки изменились. */
    fun notifyWallpaperChanged(context: Context) {
        context.sendBroadcast(
            android.content.Intent(ACTION_RECIPE_CHANGED)
                .setPackage(context.packageName)
        )
    }

    const val ACTION_RECIPE_CHANGED = "com.wallgen.live.RECIPE_CHANGED"
}

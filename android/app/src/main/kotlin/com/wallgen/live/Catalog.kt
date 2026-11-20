package com.wallgen.live

import android.content.Context
import org.json.JSONObject

/** Один шаблон из каталога. */
data class Template(
    val slug: String,
    val name: String,
    val category: String,
    val recipe: WallRecipe,
)

/**
 * Каталог шаблонов, вариантов и палитр.
 *
 * Данные лежат в `assets/index.json`, `assets/generators.json`, `assets/palettes.json`
 * и генерируются из тех же файлов, что использует десктопная версия.
 */
object Catalog {
    private var templatesCache: List<Template>? = null
    private var generatorsCache: LinkedHashMap<String, List<String>>? = null
    private var palettesCache: LinkedHashMap<String, List<String>>? = null

    fun templates(context: Context): List<Template> {
        templatesCache?.let { return it }
        val json = context.assets.open("index.json").bufferedReader().use { it.readText() }
        val array = org.json.JSONArray(json)
        val list = ArrayList<Template>(array.length())
        for (i in 0 until array.length()) {
            val o = array.getJSONObject(i)
            list.add(
                Template(
                    slug = o.getString("slug"),
                    name = o.getString("name"),
                    category = o.getString("category"),
                    recipe = WallRecipe.fromJson(o),
                )
            )
        }
        templatesCache = list
        return list
    }

    fun generators(context: Context): LinkedHashMap<String, List<String>> {
        generatorsCache?.let { return it }
        val json = context.assets.open("generators.json").bufferedReader().use { it.readText() }
        val root = JSONObject(json)
        val map = LinkedHashMap<String, List<String>>()
        for (key in root.keys()) {
            val variants = root.getJSONObject(key).getJSONArray("variants")
            map[key] = (0 until variants.length()).map { variants.getString(it) }
        }
        generatorsCache = map
        return map
    }

    fun palettes(context: Context): LinkedHashMap<String, List<String>> {
        palettesCache?.let { return it }
        val json = context.assets.open("palettes.json").bufferedReader().use { it.readText() }
        val root = JSONObject(json)
        val map = LinkedHashMap<String, List<String>>()
        for (key in root.keys()) {
            val arr = root.getJSONArray(key)
            map[key] = (0 until arr.length()).map { arr.getString(it) }
        }
        palettesCache = map
        return map
    }

    fun categoryTitle(category: String): String = when (category) {
        "flow" -> "Потоки"
        "ink" -> "Чернила"
        "neon" -> "Неон"
        "space" -> "Космос"
        "pattern" -> "Паттерны"
        else -> category
    }
}

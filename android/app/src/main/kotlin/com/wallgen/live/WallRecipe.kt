package com.wallgen.live

import org.json.JSONObject

/**
 * Все параметры обоев в одном месте.
 *
 * Совпадает с TOML-рецептом ядра: [toToml] даёт строку, которую понимает Rust.
 */
data class WallRecipe(
    var generator: String = "ribbon",
    var variant: Int = 0,
    var seed: Int = 42,
    var scale: Float = 1.0f,
    var warp: Float = 0.55f,
    var detail: Float = 5.0f,
    var contrast: Float = 1.0f,
    var bands: Float = 7.0f,
    var gloss: Float = 0.55f,

    var palette: String = "monty",
    var customColors: String = "",
    var reverse: Boolean = false,

    var noise: Float = 0.035f,
    var blur: Float = 0.0f,

    var vignette: Float = 0.35f,
    var bloom: Float = 0.0f,
    var chromatic: Float = 0.0f,
    var saturation: Float = 1.04f,
    var brightness: Float = 1.0f,

    var speed: Float = 1.0f,
    var fpsActive: Int = 60,
    var fpsPowersave: Int = 30,
) {
    fun copyAll(): WallRecipe = copy()

    /** TOML для нативного ядра. */
    fun toToml(width: Int, height: Int, audioEnabled: Boolean): String {
        val paletteLine = if (customColors.isNotBlank()) {
            val stops = customColors.split(',')
                .map { it.trim() }
                .filter { it.isNotEmpty() }
                .joinToString(", ") { "\"$it\"" }
            if (stops.isEmpty()) "palette = \"$palette\"" else "palette = [$stops]"
        } else {
            "palette = \"$palette\""
        }

        return buildString {
            appendLine("[generator]")
            appendLine("kind = \"$generator\"")
            appendLine("variant = $variant")
            appendLine("seed = $seed")
            appendLine("scale = ${f(scale)}")
            appendLine("warp = ${f(warp)}")
            appendLine("detail = ${f(detail)}")
            appendLine("contrast = ${f(contrast)}")
            appendLine("bands = ${f(bands)}")
            appendLine("gloss = ${f(gloss)}")
            appendLine()
            appendLine("[colors]")
            appendLine(paletteLine)
            appendLine("reverse = $reverse")
            appendLine()
            appendLine("[noise]")
            appendLine("amount = ${f(noise)}")
            appendLine("size = 1.0")
            appendLine()
            appendLine("[blur]")
            appendLine("radius = ${f(blur)}")
            appendLine("iterations = 2")
            appendLine()
            appendLine("[post]")
            appendLine("vignette = ${f(vignette)}")
            appendLine("chromatic = ${f(chromatic)}")
            appendLine("bloom = ${f(bloom)}")
            appendLine("brightness = ${f(brightness)}")
            appendLine("saturation = ${f(saturation)}")
            appendLine("hue_shift = 0.0")
            appendLine("dither = true")
            appendLine()
            appendLine("[animation]")
            appendLine("enabled = true")
            appendLine("speed = ${f(speed)}")
            appendLine("time = 0.0")
            appendLine()
            appendLine("[audio]")
            appendLine("enabled = $audioEnabled")
            appendLine("source = \"system\"")
            appendLine("file = \"\"")
            appendLine("gain = 1.0")
            appendLine("attack = 0.35")
            appendLine("release = 0.12")
            appendLine("bass_speed = 0.35")
            appendLine("beat_flash = 0.55")
            appendLine("treble_detail = 0.30")
            appendLine("auto_gain = true")
            appendLine()
            appendLine("[power]")
            appendLine("fps_active = $fpsActive")
            appendLine("fps_powersave = $fpsPowersave")
            appendLine("fps_min = 10")
            appendLine("fps_max = 120")
            appendLine("adaptive_resolution = true")
            appendLine()
            appendLine("[output]")
            appendLine("width = $width")
            appendLine("height = $height")
            appendLine("format = \"png\"")
        }
    }

    companion object {
        private fun f(v: Float): String {
            val rounded = Math.round(v * 1000f) / 1000f
            return if (rounded == rounded.toInt().toFloat()) {
                rounded.toInt().toString()
            } else {
                rounded.toString()
            }
        }

        fun fromJson(o: JSONObject): WallRecipe = WallRecipe(
            generator = o.optString("generator", "ribbon"),
            variant = o.optInt("variant", 0),
            seed = o.optInt("seed", 42),
            scale = o.optDouble("scale", 1.0).toFloat(),
            warp = o.optDouble("warp", 0.55).toFloat(),
            detail = o.optDouble("detail", 5.0).toFloat(),
            contrast = o.optDouble("contrast", 1.0).toFloat(),
            bands = o.optDouble("bands", 7.0).toFloat(),
            gloss = o.optDouble("gloss", 0.55).toFloat(),
            palette = o.optString("palette", "monty"),
            noise = o.optDouble("noise", 0.035).toFloat(),
            blur = o.optDouble("blur", 0.0).toFloat(),
            vignette = o.optDouble("vignette", 0.35).toFloat(),
            bloom = o.optDouble("bloom", 0.0).toFloat(),
        )
    }
}

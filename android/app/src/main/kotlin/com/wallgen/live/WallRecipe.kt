package com.wallgen.live

import org.json.JSONArray
import org.json.JSONObject

/** Правило энергосбережения — зеркало `PowerRule` из ядра. */
data class PowerRule(
    /** Условие: on_battery, silence, screen_off, locked, hidden, idle, fullscreen_app, occluded. */
    var condition: String = "on_battery",
    /** Секунды для idle/silence. */
    var secs: Float = 0f,
    /** Действие: pause, throttle, set_fps, reduce_resolution. */
    var action: String = "throttle",
    /** Частота для set_fps. */
    var fps: Int = 30,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("when", condition)
        put("secs", secs.toDouble())
        put("action", action)
        put("fps", fps)
    }

    companion object {
        fun fromJson(o: JSONObject): PowerRule = PowerRule(
            condition = o.optString("when", "on_battery"),
            secs = o.optDouble("secs", 0.0).toFloat(),
            action = o.optString("action", "throttle"),
            fps = o.optInt("fps", 30),
        )
    }
}

/** Готовые наборы качества. */
enum class QualityPreset { ECONOMY, BALANCE, MAXIMUM }

/**
 * Все параметры обоев в одном месте.
 *
 * Совпадает с TOML-рецептом ядра: [toToml] даёт строку, которую понимает Rust.
 */
data class WallRecipe(
    // --- генератор
    var generator: String = "ribbon",
    var variant: Int = 0,
    var seed: Int = 42,
    var scale: Float = 1.0f,
    var warp: Float = 0.55f,
    var detail: Float = 5.0f,
    var contrast: Float = 1.0f,
    var bands: Float = 7.0f,
    var gloss: Float = 0.55f,

    // --- цвет
    var palette: String = "monty",
    var customColors: String = "",
    var reverse: Boolean = false,

    // --- шум и размытие
    var noise: Float = 0.035f,
    var noiseSize: Float = 1.0f,
    var blur: Float = 0.0f,
    var blurIterations: Int = 2,

    // --- пост-обработка
    var vignette: Float = 0.35f,
    var bloom: Float = 0.0f,
    var chromatic: Float = 0.0f,
    var saturation: Float = 1.04f,
    var brightness: Float = 1.0f,
    var hueShift: Float = 0.0f,
    var dither: Boolean = true,

    // --- анимация
    var animationEnabled: Boolean = true,
    var speed: Float = 1.0f,

    // --- звук
    var audioEnabled: Boolean = false,
    var audioGain: Float = 1.0f,
    var audioAttack: Float = 0.35f,
    var audioRelease: Float = 0.12f,
    var bassSpeed: Float = 0.35f,
    var beatFlash: Float = 0.55f,
    var trebleDetail: Float = 0.30f,
    var autoGain: Boolean = true,

    // --- энергосбережение
    var fpsActive: Int = 60,
    var fpsPowersave: Int = 30,
    var fpsMin: Int = 10,
    var fpsMax: Int = 120,
    var adaptiveResolution: Boolean = true,
    var resolutionScale: Float = 1.0f,
    var rules: List<PowerRule> = defaultRules(),

    /** Последний выбранный пресет (только для интерфейса). */
    var preset: QualityPreset? = null,
) {
    fun copyAll(): WallRecipe = copy()

    /** Применить пресет качества, сохраняя стиль и палитру. */
    fun withPreset(p: QualityPreset): WallRecipe = when (p) {
        QualityPreset.ECONOMY -> copy(
            resolutionScale = 0.5f,
            fpsActive = 20,
            fpsPowersave = 15,
            blur = 0f,
            bloom = 0f,
            adaptiveResolution = true,
            preset = p,
        )
        QualityPreset.BALANCE -> copy(
            resolutionScale = 0.7f,
            fpsActive = 30,
            fpsPowersave = 20,
            blur = blur.coerceAtMost(24f),
            adaptiveResolution = true,
            preset = p,
        )
        QualityPreset.MAXIMUM -> copy(
            resolutionScale = 1.0f,
            fpsActive = 60,
            fpsPowersave = 30,
            adaptiveResolution = true,
            preset = p,
        )
    }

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
            appendLine("size = ${f(noiseSize)}")
            appendLine()
            appendLine("[blur]")
            appendLine("radius = ${f(blur)}")
            appendLine("iterations = ${blurIterations.coerceIn(1, 8)}")
            appendLine()
            appendLine("[post]")
            appendLine("vignette = ${f(vignette)}")
            appendLine("chromatic = ${f(chromatic)}")
            appendLine("bloom = ${f(bloom)}")
            appendLine("brightness = ${f(brightness)}")
            appendLine("saturation = ${f(saturation)}")
            appendLine("hue_shift = ${f(hueShift)}")
            appendLine("dither = $dither")
            appendLine()
            appendLine("[animation]")
            appendLine("enabled = $animationEnabled")
            appendLine("speed = ${f(speed)}")
            appendLine("time = 0.0")
            appendLine()
            appendLine("[audio]")
            appendLine("enabled = $audioEnabled")
            appendLine("source = \"system\"")
            appendLine("file = \"\"")
            appendLine("gain = ${f(audioGain)}")
            appendLine("attack = ${f(audioAttack)}")
            appendLine("release = ${f(audioRelease)}")
            appendLine("bass_speed = ${f(bassSpeed)}")
            appendLine("beat_flash = ${f(beatFlash)}")
            appendLine("treble_detail = ${f(trebleDetail)}")
            appendLine("auto_gain = $autoGain")
            appendLine()
            appendLine("[power]")
            appendLine("fps_active = $fpsActive")
            appendLine("fps_powersave = $fpsPowersave")
            appendLine("fps_min = $fpsMin")
            appendLine("fps_max = $fpsMax")
            appendLine("adaptive_resolution = $adaptiveResolution")
            appendLine("resolution_scale = ${f(resolutionScale)}")
            appendLine()
            for (rule in rules) {
                appendLine("[[power.rules]]")
                appendLine("when = \"${rule.condition}\"")
                appendLine("secs = ${f(rule.secs)}")
                if (rule.action == "set_fps") {
                    appendLine("action = { set_fps = ${rule.fps.coerceIn(1, 240)} }")
                } else {
                    appendLine("action = \"${rule.action}\"")
                }
                appendLine()
            }
            appendLine("[output]")
            appendLine("width = $width")
            appendLine("height = $height")
            appendLine("format = \"png\"")
        }
    }

    fun toJson(): JSONObject = JSONObject().apply {
        put("generator", generator)
        put("variant", variant)
        put("seed", seed)
        put("scale", scale.toDouble())
        put("warp", warp.toDouble())
        put("detail", detail.toDouble())
        put("contrast", contrast.toDouble())
        put("bands", bands.toDouble())
        put("gloss", gloss.toDouble())
        put("palette", palette)
        put("custom", customColors)
        put("reverse", reverse)
        put("noise", noise.toDouble())
        put("noise_size", noiseSize.toDouble())
        put("blur", blur.toDouble())
        put("blur_iterations", blurIterations)
        put("vignette", vignette.toDouble())
        put("bloom", bloom.toDouble())
        put("chromatic", chromatic.toDouble())
        put("saturation", saturation.toDouble())
        put("brightness", brightness.toDouble())
        put("hue_shift", hueShift.toDouble())
        put("dither", dither)
        put("animation", animationEnabled)
        put("speed", speed.toDouble())
        put("audio", audioEnabled)
        put("audio_gain", audioGain.toDouble())
        put("audio_attack", audioAttack.toDouble())
        put("audio_release", audioRelease.toDouble())
        put("bass_speed", bassSpeed.toDouble())
        put("beat_flash", beatFlash.toDouble())
        put("treble_detail", trebleDetail.toDouble())
        put("auto_gain", autoGain)
        put("fps_active", fpsActive)
        put("fps_powersave", fpsPowersave)
        put("fps_min", fpsMin)
        put("fps_max", fpsMax)
        put("adaptive", adaptiveResolution)
        put("resolution_scale", resolutionScale.toDouble())
        put("preset", preset?.name ?: "")
        put(
            "rules",
            JSONArray().apply { rules.forEach { put(it.toJson()) } },
        )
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

        fun defaultRules(): List<PowerRule> = listOf(
            PowerRule("screen_off", 0f, "pause"),
            PowerRule("locked", 0f, "pause"),
            PowerRule("hidden", 0f, "pause"),
            PowerRule("on_battery", 0f, "throttle"),
            PowerRule("silence", 20f, "throttle"),
        )

        /** Пресет по возможностям устройства. */
        fun presetForDevice(lowRam: Boolean, memoryClassMb: Int): QualityPreset = when {
            lowRam || memoryClassMb <= 192 -> QualityPreset.ECONOMY
            memoryClassMb <= 384 -> QualityPreset.BALANCE
            else -> QualityPreset.MAXIMUM
        }

        fun fromJson(o: JSONObject): WallRecipe {
            val presetName = o.optString("preset", "")
            val preset = QualityPreset.entries.firstOrNull { it.name == presetName }
            val rules = o.optJSONArray("rules")?.let { arr ->
                (0 until arr.length()).map { PowerRule.fromJson(arr.getJSONObject(it)) }
            } ?: defaultRules()

            return WallRecipe(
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
                customColors = o.optString("custom", ""),
                reverse = o.optBoolean("reverse", false),
                noise = o.optDouble("noise", 0.035).toFloat(),
                noiseSize = o.optDouble("noise_size", 1.0).toFloat(),
                blur = o.optDouble("blur", 0.0).toFloat(),
                blurIterations = o.optInt("blur_iterations", 2),
                vignette = o.optDouble("vignette", 0.35).toFloat(),
                bloom = o.optDouble("bloom", 0.0).toFloat(),
                chromatic = o.optDouble("chromatic", 0.0).toFloat(),
                saturation = o.optDouble("saturation", 1.04).toFloat(),
                brightness = o.optDouble("brightness", 1.0).toFloat(),
                hueShift = o.optDouble("hue_shift", 0.0).toFloat(),
                dither = o.optBoolean("dither", true),
                animationEnabled = o.optBoolean("animation", true),
                speed = o.optDouble("speed", 1.0).toFloat(),
                audioEnabled = o.optBoolean("audio", false),
                audioGain = o.optDouble("audio_gain", 1.0).toFloat(),
                audioAttack = o.optDouble("audio_attack", 0.35).toFloat(),
                audioRelease = o.optDouble("audio_release", 0.12).toFloat(),
                bassSpeed = o.optDouble("bass_speed", 0.35).toFloat(),
                beatFlash = o.optDouble("beat_flash", 0.55).toFloat(),
                trebleDetail = o.optDouble("treble_detail", 0.30).toFloat(),
                autoGain = o.optBoolean("auto_gain", true),
                fpsActive = o.optInt("fps_active", 60),
                fpsPowersave = o.optInt("fps_powersave", 30),
                fpsMin = o.optInt("fps_min", 10),
                fpsMax = o.optInt("fps_max", 120),
                adaptiveResolution = o.optBoolean("adaptive", true),
                resolutionScale = o.optDouble("resolution_scale", 1.0).toFloat(),
                rules = rules,
                preset = preset,
            )
        }
    }
}

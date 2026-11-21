package com.wallgen.live

/**
 * Мост в Rust-ядро (crate `wallgen-android`).
 *
 * Все методы вызывают нативную реализацию из `libwallgen_android.so`.
 */
object WallgenNative {
    init {
        System.loadLibrary("wallgen_android")
    }

    /**
     * Создать движок из TOML-рецепта. Возвращает 0 при ошибке.
     *
     * [lowMemory] включает рабочие текстуры `Rgba8Unorm` вместо `Rgba16Float` —
     * вдвое меньше видеопамяти на слабых устройствах.
     */
    @JvmStatic
    external fun nativeCreate(recipeToml: String, lowMemory: Boolean): Long

    /** Привязать `android.view.Surface`. */
    @JvmStatic
    external fun nativeAttachSurface(handle: Long, surface: android.view.Surface): Boolean

    /** Сообщить новый размер поверхности. */
    @JvmStatic
    external fun nativeResize(handle: Long, width: Int, height: Int)

    /** Нарисовать кадр в момент времени [timeSeconds]. */
    @JvmStatic
    external fun nativeDraw(handle: Long, timeSeconds: Double)

    /**
     * Интервал между кадрами в миллисекундах с учётом `[power]`.
     *
     * [powersave] — телефон в режиме экономии или на низком заряде.
     */
    @JvmStatic
    external fun nativeFrameIntervalMs(handle: Long, powersave: Boolean): Int

    /** Источник звука: 0 — отвязать. */
    @JvmStatic
    external fun nativeBindAudio(handle: Long, audioHandle: Long)

    /** Обновить рецепт у запущенного движка (превью, живые обои). */
    @JvmStatic
    external fun nativeSetRecipe(handle: Long, recipeToml: String): Boolean

    /**
     * Отрисовать кадр в массив ARGB (для миниатюр, статичных обоев и PNG).
     *
     * @param width/height ограничены 16..4096
     * @param time секунды анимации
     */
    @JvmStatic
    external fun nativeRenderArgb(
        recipeToml: String,
        width: Int,
        height: Int,
        time: Double,
    ): IntArray

    /** Текущий рабочий масштаб рендера (адаптивное разрешение). */
    @JvmStatic
    external fun nativeRenderScale(handle: Long): Float

    /** Экономить видеопамять в оффскрин-рендере. */
    @JvmStatic
    external fun nativeSetLowMemory(low: Boolean)

    /** Освободить движок. */
    @JvmStatic
    external fun nativeDestroy(handle: Long)
}

/** Мост для захвата звука (`AudioPlaybackCapture`). */
object AudioBridge {
    /** Создать анализатор под частоту [sampleRate]. */
    @JvmStatic
    external fun nativeCreate(sampleRate: Int, attack: Float, release: Float): Long

    /** Подать PCM 16-бит interleaved. */
    @JvmStatic
    external fun nativeFeed(handle: Long, samples: ShortArray, channels: Int)

    /** Обновить сглаживание, автогромкость и усиление. */
    @JvmStatic
    external fun nativeSetBehaviour(
        handle: Long,
        attack: Float,
        release: Float,
        autoGain: Boolean,
        gain: Float,
    )

    /** [bass, mid, treble, level, beat, beatPhase, silence] */
    @JvmStatic
    external fun nativeSpectrum(handle: Long): FloatArray

    @JvmStatic
    external fun nativeDestroy(handle: Long)

    /** Текущий захват (им делятся обои и сервис). */
    @Volatile
    var currentHandle: Long = 0L
}

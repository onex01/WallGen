package com.wallgen.live

import android.content.Context
import android.graphics.Bitmap
import android.util.Log
import android.view.ViewGroup
import android.widget.ImageView
import androidx.core.view.setPadding

/**
 * Живой предпросмотр обоев.
 *
 * Рисует кадры в фоне через нативное ядро (`nativeRenderArgb`) и показывает их
 * в [ImageView]. Такой путь не зависит от особенностей Surface/TextureView на
 * разных GPU и работает одинаково на всех устройствах.
 */
class PreviewView(context: Context) : ImageView(context) {

    @Volatile
    private var running = false

    private var worker: Thread? = null

    @Volatile
    private var pendingToml: String? = null

    @Volatile
    private var captureHandle = 0L

    private var timeSec = 0.0

    /** Размер кадра предпросмотра (меньше — быстрее). */
    private var renderWidth = 360
    private var renderHeight = 480

    /** Кадров в секунду предпросмотра. */
    var targetFps: Int = 15

    var onFps: ((Int) -> Unit)? = null

    init {
        scaleType = ScaleType.CENTER_CROP
        layoutParams = ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
        )
    }

    /** Сообщить размеры карточки, чтобы рендерить в тех же пропорциях. */
    fun setFrameSize(widthPx: Int, heightPx: Int) {
        if (widthPx <= 0 || heightPx <= 0) return
        val maxSide = 420f
        val k = minOf(maxSide / widthPx, maxSide / heightPx, 1f)
        renderWidth = (widthPx * k).toInt().coerceAtLeast(64)
        renderHeight = (heightPx * k).toInt().coerceAtLeast(64)
    }

    fun setRecipe(toml: String) {
        pendingToml = toml
    }

    fun setAudioCapture(value: Long) {
        captureHandle = value
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        start()
    }

    override fun onDetachedFromWindow() {
        stop()
        super.onDetachedFromWindow()
    }

    private fun start() {
        if (worker != null) return
        running = true
        worker = Thread({ loop() }, "wallgen-preview").also { it.start() }
    }

    private fun stop() {
        running = false
        worker?.join(900)
        worker = null
    }

    private fun loop() {
        var waited = 0
        while (running && pendingToml == null && waited < 4000) {
            Thread.sleep(25)
            waited += 25
        }
        if (!running) return

        var frames = 0
        var fpsStart = System.nanoTime()
        var last = 0L

        while (running) {
            val toml = pendingToml ?: break
            val now = System.nanoTime()
            if (last == 0L) last = now
            timeSec += ((now - last) / 1_000_000_000.0).coerceIn(0.0, 0.15)
            last = now

            // снимок размеров: setFrameSize может поменять их во время рендера
            val w = renderWidth
            val hgt = renderHeight
            val pixels = runCatching {
                WallgenNative.nativeRenderArgb(toml, w, hgt, timeSec)
            }.getOrElse {
                Log.e(TAG, "render: ${it.message}")
                null
            }

            if (pixels != null && pixels.size == w * hgt) {
                val bmp = Bitmap.createBitmap(pixels, w, hgt, Bitmap.Config.ARGB_8888)
                post { setImageBitmap(bmp) }
            } else if (pixels != null) {
                Log.w(TAG, "неверный размер кадра: ${pixels.size} != ${w * hgt}")
            }

            frames++
            val elapsed = (System.nanoTime() - fpsStart) / 1_000_000_000.0
            if (elapsed >= 1.0) {
                val fps = (frames / elapsed).toInt()
                post { onFps?.invoke(fps) }
                frames = 0
                fpsStart = System.nanoTime()
            }

            val frameMs = (1000.0 / targetFps.coerceIn(1, 60)).toLong()
            val busy = ((System.nanoTime() - now) / 1_000_000).toLong()
            val nap = frameMs - busy
            if (nap > 0) Thread.sleep(nap)
        }
    }

    companion object {
        private const val TAG = "wallgen-preview"
    }
}

package com.wallgen.live

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Handler
import android.os.Looper
import android.util.Log
import java.io.File
import java.util.concurrent.Executors

/**
 * Миниатюры шаблонов: рендерятся нативно, кэшируются на диск.
 */
class ThumbnailLoader(
    private val context: Context,
    private val width: Int = 168,
    private val height: Int = 224,
) {
    private val executor = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val memory = HashMap<String, Bitmap>()
    private val cacheDir = File(context.cacheDir, "thumbs-v4").apply { mkdirs() }

    fun cached(slug: String): Bitmap? = memory[slug]

    /** Загрузить (из кэша или отрисовать) и вызвать [onReady] в UI-потоке. */
    fun load(slug: String, recipe: WallRecipe, onReady: (Bitmap) -> Unit) {
        memory[slug]?.let {
            onReady(it)
            return
        }

        executor.execute {
            val file = File(cacheDir, "$slug.png")
            var bitmap: Bitmap? = null

            if (file.exists()) {
                bitmap = runCatching { BitmapFactory.decodeFile(file.absolutePath) }.getOrNull()
            }

            if (bitmap == null) {
                bitmap = runCatching {
                    val toml = recipe.toToml(width, height, audioEnabled = false)
                    val pixels = WallgenNative.nativeRenderArgb(toml, width, height, 0.0)
                    if (pixels.isEmpty()) {
                        null
                    } else {
                        val bmp = Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888)
                        runCatching {
                            file.outputStream().use { out ->
                                bmp.compress(Bitmap.CompressFormat.PNG, 90, out)
                            }
                        }
                        bmp
                    }
                }.getOrElse {
                    Log.w(TAG, "thumb $slug: ${it.message}")
                    null
                }
            }

            val result = bitmap
            if (result != null) {
                memory[slug] = result
                main.post { onReady(result) }
            }
        }
    }

    fun shutdown() {
        executor.shutdownNow()
        memory.clear()
    }

    companion object {
        private const val TAG = "wallgen-thumbs"
    }
}

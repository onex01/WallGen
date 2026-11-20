package com.wallgen.live

import android.app.WallpaperManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.util.DisplayMetrics
import android.view.WindowManager

/** Установка обоев и сохранение картинок. */
object WallpaperSetup {
    private const val TAG = "wallgen-wall"

    data class Screen(val width: Int, val height: Int)

    fun screen(context: Context): Screen {
        val wm = context.getSystemService(Context.WINDOW_SERVICE) as WindowManager
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val bounds = wm.currentWindowMetrics.bounds
            // обои по короткой стороне — высота экрана
            Screen(bounds.width(), bounds.height())
        } else {
            val metrics = DisplayMetrics()
            @Suppress("DEPRECATION")
            wm.defaultDisplay.getRealMetrics(metrics)
            Screen(metrics.widthPixels, metrics.heightPixels)
        }
    }

    /** Отрисовать полноэкранный кадр. */
    fun render(context: Context, recipe: WallRecipe, scale: Float = 1.0f): Bitmap? {
        val screen = screen(context)
        val w = (screen.width * scale).toInt().coerceAtLeast(64)
        val h = (screen.height * scale).toInt().coerceAtLeast(64)
        val toml = recipe.toToml(w, h, audioEnabled = false)
        val pixels = WallgenNative.nativeRenderArgb(toml, w, h, 0.0)
        if (pixels.isEmpty()) return null
        return Bitmap.createBitmap(pixels, w, h, Bitmap.Config.ARGB_8888)
    }

    /**
     * Поставить статичные обои (домой и на экран блокировки).
     *
     * Сначала снимаем живые обои: пока активен WallpaperService, статичная
     * картинка остаётся за ним и её не видно.
     */
    fun setStatic(context: Context, bitmap: Bitmap): Boolean {
        android.util.Log.i(TAG, "setStatic ${bitmap.width}x${bitmap.height}")

        // Живые обои перекрывают статичную картинку — сначала снимаем их.
        // На части прошивок clear() требует права и падает, поэтому отдельно.
        val manager = WallpaperManager.getInstance(context)
        @Suppress("DEPRECATION")
        val systemFlag = WallpaperManager.FLAG_SYSTEM
        val lockFlag = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            WallpaperManager.FLAG_LOCK
        } else {
            systemFlag
        }

        val liveActive = manager.wallpaperInfo != null
        if (liveActive) {
            runCatching { manager.clear(systemFlag) }
                .onFailure { android.util.Log.w(TAG, "clear system: ${it.message}") }
            runCatching { manager.clear(lockFlag) }
                .onFailure { android.util.Log.w(TAG, "clear lock: ${it.message}") }
            // даём системе применить снятие живых обоев
            Thread.sleep(250)
        }

        // 1) домой + блокировка
        val okBoth = runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                manager.setBitmap(bitmap, null, true, systemFlag or lockFlag)
            } else {
                @Suppress("DEPRECATION")
                manager.setBitmap(bitmap)
            }
            true
        }.getOrElse {
            android.util.Log.w(TAG, "setBitmap both: ${it.message}")
            false
        }

        if (okBoth) return true

        // 2) запасной путь — только домашний экран
        return runCatching {
            @Suppress("DEPRECATION")
            manager.setBitmap(bitmap)
            true
        }.getOrElse {
            android.util.Log.e(TAG, "setStatic failed: ${it.message}")
            false
        }
    }


    /** Сохранить PNG в галерею (Pictures/wallgen). */
    fun saveToGallery(context: Context, bitmap: Bitmap, name: String): Uri? = runCatching {
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, name)
            put(MediaStore.Images.Media.MIME_TYPE, "image/png")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(
                    MediaStore.Images.Media.RELATIVE_PATH,
                    Environment.DIRECTORY_PICTURES + "/wallgen",
                )
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
        }

        val resolver = context.contentResolver
        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
            ?: return null
        resolver.openOutputStream(uri)?.use { out ->
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            values.clear()
            values.put(MediaStore.Images.Media.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
        }
        uri
    }.getOrNull()

    /** Открыть системный выбор живых обоев. */
    fun openLivePicker(context: Context) {
        val component = android.content.ComponentName(context, WallgenWallpaperService::class.java)
        val intent = Intent(WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER).apply {
            putExtra(WallpaperManager.EXTRA_LIVE_WALLPAPER_COMPONENT, component)
        }
        runCatching { context.startActivity(intent) }
    }
}

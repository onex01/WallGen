package com.wallgen.live

import android.content.Context
import android.graphics.PixelFormat
import android.os.Handler
import android.os.HandlerThread
import android.os.PowerManager
import android.service.wallpaper.WallpaperService
import android.util.Log
import android.view.SurfaceHolder

/**
 * Живые обои: `WallpaperService` + wgpu (Vulkan, с откатом на GLES).
 *
 * Энергосбережение:
 * - при потере видимости (`onVisibilityChanged(false)`) отрисовка останавливается;
 * - при выключенном/заблокированном экране кадры пропускаются;
 * - целевой FPS берётся из рецепта (`power.fps_active` / `fps_powersave`).
 */
class WallgenWallpaperService : WallpaperService() {

    override fun onCreateEngine(): Engine = GlEngine()

    inner class GlEngine : Engine() {
        private var handle = 0L
        private var thread: HandlerThread? = null
        private var handler: Handler? = null
        private var visible = false
        private var timeSec = 0.0
        private var lastFrameNanos = 0L
        private var frames = 0
        private var audioBound = 0L
        private var lastAudioCheck = 0L
        private var power: PowerManager? = null

        @Volatile
        private var surfaceReady = false

        private val frame = object : Runnable {
            override fun run() {
                val h = handler ?: return
                if (!visible || !surfaceReady || handle == 0L) {
                    h.postDelayed(this, 250)
                    return
                }

                val pm = power ?: getSystemService(Context.POWER_SERVICE) as PowerManager
                power = pm
                if (!pm.isInteractive) {
                    // экран выключен — не тратим батарею
                    h.postDelayed(this, 500)
                    return
                }

                val now = System.nanoTime()
                if (now - lastAudioCheck > 1_000_000_000L) {
                    lastAudioCheck = now
                    val current = AudioBridge.currentHandle
                    if (current != audioBound) {
                        WallgenNative.nativeBindAudio(handle, current)
                        audioBound = current
                    }
                }
                if (lastFrameNanos == 0L) lastFrameNanos = now
                val dt = (now - lastFrameNanos) / 1_000_000_000.0
                lastFrameNanos = now
                timeSec += dt.coerceIn(0.0, 0.1)

                try {
                    WallgenNative.nativeDraw(handle, timeSec)
                    if (frames++ % 120 == 0) Log.i(TAG, "frames=$frames t=$timeSec")
                } catch (t: Throwable) {
                    Log.e(TAG, "draw failed", t)
                    h.postDelayed(this, 1000)
                    return
                }
                h.postDelayed(this, FRAME_DELAY_MS)
            }
        }

        override fun onCreate(surfaceHolder: SurfaceHolder) {
            Log.i(TAG, "engine onCreate")
            super.onCreate(surfaceHolder)
            setOffsetNotificationsEnabled(true)
            setTouchEventsEnabled(false)
            surfaceHolder.setFormat(PixelFormat.OPAQUE)

            val filter = android.content.IntentFilter(WallStore.ACTION_RECIPE_CHANGED)
            if (android.os.Build.VERSION.SDK_INT >= 33) {
                registerReceiver(recipeReceiver, filter, android.content.Context.RECEIVER_NOT_EXPORTED)
            } else {
                @Suppress("UnspecifiedRegisterReceiverFlag")
                registerReceiver(recipeReceiver, filter)
            }

            val dm = resources.displayMetrics
            val toml = WallStore.recipeFor(
                this@WallgenWallpaperService,
                dm.widthPixels,
                dm.heightPixels,
                WallStore.audioEnabled(this@WallgenWallpaperService),
            )
            Log.i(TAG, "creating native engine, ${dm.widthPixels}x${dm.heightPixels}")
            handle = WallgenNative.nativeCreate(toml)
            Log.i(TAG, "native handle=$handle")
            if (handle == 0L) {
                Log.e(TAG, "не удалось создать движок обоев")
            }
        }

        override fun onSurfaceCreated(holder: SurfaceHolder) {
            val frame = holder.surfaceFrame
            Log.i(TAG, "onSurfaceCreated handle=$handle frame=${frame.width()}x${frame.height()}")
            super.onSurfaceCreated(holder)
            if (handle == 0L) return
            val ok = runCatching {
                WallgenNative.nativeAttachSurface(handle, holder.surface)
            }.getOrElse {
                Log.e(TAG, "attach threw", it)
                false
            }
            Log.i(TAG, "attachSurface=$ok")

            if (!ok) {
                Log.e(TAG, "не удалось привязать поверхность")
                return
            }

            surfaceReady = true
            val audio = AudioBridge.currentHandle
            if (audio != 0L) WallgenNative.nativeBindAudio(handle, audio)
            audioBound = audio
            startLoop()
        }

        override fun onSurfaceChanged(
            holder: SurfaceHolder,
            format: Int,
            width: Int,
            height: Int,
        ) {
            Log.i(TAG, "surface changed ${width}x$height")
            super.onSurfaceChanged(holder, format, width, height)
            if (handle != 0L) WallgenNative.nativeResize(handle, width, height)
        }

        override fun onSurfaceDestroyed(holder: SurfaceHolder) {
            surfaceReady = false
            stopLoop()
            super.onSurfaceDestroyed(holder)
        }

        private val recipeReceiver = object : android.content.BroadcastReceiver() {
            override fun onReceive(context: android.content.Context?, intent: android.content.Intent?) {
                val h = handle
                if (h == 0L) return
                val dm = resources.displayMetrics
                val toml = WallStore.recipeFor(
                    this@WallgenWallpaperService,
                    dm.widthPixels,
                    dm.heightPixels,
                    WallStore.audioEnabled(this@WallgenWallpaperService),
                )
                runCatching { WallgenNative.nativeSetRecipe(h, toml) }
                    .onFailure { Log.w(TAG, "reload recipe: ${it.message}") }
            }
        }

        override fun onVisibilityChanged(visible: Boolean) {
            this.visible = visible
            if (visible) startLoop() else stopLoop()
            super.onVisibilityChanged(visible)
        }

        override fun onDestroy() {
            runCatching { unregisterReceiver(recipeReceiver) }
            stopLoop()
            if (handle != 0L) {
                WallgenNative.nativeDestroy(handle)
                handle = 0L
            }
            super.onDestroy()
        }

        private fun startLoop() {
            if (thread != null) return
            val t = HandlerThread("wallgen-render")
            t.start()
            thread = t
            val h = Handler(t.looper)
            handler = h
            lastFrameNanos = 0L
            h.post(frame)
        }

        private fun stopLoop() {
            handler?.removeCallbacksAndMessages(null)
            handler = null
            thread?.quitSafely()
            thread = null
        }
    }

    companion object {
        private const val TAG = "wallgen"
        private const val FRAME_DELAY_MS = 16L // до 60 fps, дальше ограничивает ядро
    }
}

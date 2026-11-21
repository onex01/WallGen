package com.wallgen.live

import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.PixelFormat
import android.os.BatteryManager
import android.os.Build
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
 * - при потере видимости (`onVisibilityChanged(false)`) цикл останавливается;
 * - при выключенном экране кадры пропускаются;
 * - частота берётся из рецепта (`[power]`), а не жёстко 60 fps;
 * - в режиме экономии энергии или при низком заряде — `fps_powersave`;
 * - разрешение сцены задаёт `power.resolution_scale`.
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
        private var battery: BatteryManager? = null
        private var powersave = false
        private var lastPowerCheck = 0L
        private var drawTotalMs = 0.0

        @Volatile
        private var surfaceReady = false

        private val frame = object : Runnable {
            override fun run() {
                val h = handler ?: return
                if (!visible || !surfaceReady || handle == 0L) {
                    h.postDelayed(this, 250)
                    return
                }

                val now = System.nanoTime()

                // экран выключен — не тратим батарею
                val pm = power ?: (getSystemService(Context.POWER_SERVICE) as PowerManager)
                power = pm
                if (!pm.isInteractive) {
                    h.postDelayed(this, 500)
                    return
                }

                if (now - lastPowerCheck > 5_000_000_000L) {
                    lastPowerCheck = now
                    powersave = computePowersave(pm)
                }

                if (now - lastAudioCheck > 1_000_000_000L) {
                    lastAudioCheck = now
                    val current = AudioBridge.currentHandle
                    if (current != audioBound) {
                        WallgenNative.nativeBindAudio(handle, current)
                        audioBound = current
                        applyAudioBehaviour()
                    }
                }

                if (lastFrameNanos == 0L) lastFrameNanos = now
                val dt = (now - lastFrameNanos) / 1_000_000_000.0
                lastFrameNanos = now
                timeSec += dt.coerceIn(0.0, 0.1)

                val drawStart = System.nanoTime()
                try {
                    WallgenNative.nativeDraw(handle, timeSec)
                    val drawMs = (System.nanoTime() - drawStart) / 1_000_000.0
                    drawTotalMs += drawMs
                    if (frames++ % 120 == 0) {
                        val avg = drawTotalMs / 120.0
                        drawTotalMs = 0.0
                        val scale = runCatching {
                            WallgenNative.nativeRenderScale(handle)
                        }.getOrDefault(1f)
                        Log.i(
                            TAG,
                            "frames=$frames t=${"%.1f".format(timeSec)} " +
                                "avgDraw=${"%.1f".format(avg)}ms scale=${"%.2f".format(scale)} " +
                                "powersave=$powersave",
                        )
                    }
                } catch (t: Throwable) {
                    Log.e(TAG, "draw failed", t)
                    h.postDelayed(this, 1000)
                    return
                }

                // частоту задаёт ядро: учитывает fps_active/fps_powersave и правила.
                // Вычитаем время кадра, иначе фактический FPS ниже целевого.
                val interval = runCatching {
                    WallgenNative.nativeFrameIntervalMs(handle, powersave)
                }.getOrDefault(16).toLong().coerceIn(4L, 1000L)
                val spentMs = (System.nanoTime() - now) / 1_000_000L
                h.postDelayed(this, (interval - spentMs).coerceAtLeast(1L))
            }
        }

        override fun onCreate(surfaceHolder: SurfaceHolder) {
            Log.i(TAG, "engine onCreate")
            super.onCreate(surfaceHolder)
            setOffsetNotificationsEnabled(false)
            setTouchEventsEnabled(false)
            surfaceHolder.setFormat(PixelFormat.OPAQUE)

            val filter = IntentFilter(WallStore.ACTION_RECIPE_CHANGED)
            if (Build.VERSION.SDK_INT >= 33) {
                registerReceiver(recipeReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
            } else {
                @Suppress("UnspecifiedRegisterReceiverFlag")
                registerReceiver(recipeReceiver, filter)
            }

            val dm = resources.displayMetrics
            val lowMemory = WallStore.lowMemory(this@WallgenWallpaperService)
            val toml = WallStore.recipeFor(
                this@WallgenWallpaperService,
                dm.widthPixels,
                dm.heightPixels,
                WallStore.audioEnabled(this@WallgenWallpaperService),
            )
            Log.i(TAG, "creating native engine, ${dm.widthPixels}x${dm.heightPixels} lowMem=$lowMemory")
            WallgenNative.nativeSetLowMemory(lowMemory)
            handle = WallgenNative.nativeCreate(toml, lowMemory)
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
            applyAudioBehaviour()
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
            override fun onReceive(context: Context?, intent: Intent?) {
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
                applyAudioBehaviour()
            }
        }

        /** Передать анализатору параметры из рецепта. */
        private fun applyAudioBehaviour() {
            val audio = AudioBridge.currentHandle
            if (audio == 0L) return
            val recipe = WallStore.recipe(this@WallgenWallpaperService)
            runCatching {
                AudioBridge.nativeSetBehaviour(
                    audio,
                    recipe.audioAttack,
                    recipe.audioRelease,
                    recipe.autoGain,
                    recipe.audioGain,
                )
            }
        }

        private fun computePowersave(pm: PowerManager): Boolean {
            if (pm.isPowerSaveMode) return true
            val bm = battery
                ?: (getSystemService(Context.BATTERY_SERVICE) as? BatteryManager).also { battery = it }
            if (bm != null) {
                val level = bm.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)
                val charging = bm.isCharging
                if (!charging && level in 0..20) return true
            }
            return false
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
    }
}

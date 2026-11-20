package com.wallgen.live

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.annotation.RequiresApi
import kotlin.concurrent.thread

/**
 * Захват системного звука (звук любого плеера) через `AudioPlaybackCapture`.
 *
 * Работает на Android 10+ и требует разрешения на захват экрана (MediaProjection).
 * Приложения, которые запретили захват (`ALLOW_CAPTURE_BY_NONE`), звук не отдают —
 * это ограничение системы, а не приложения.
 */
class AudioCaptureService : Service() {

    private var mediaProjection: MediaProjection? = null
    private var record: AudioRecord? = null
    private var worker: Thread? = null

    @Volatile
    private var running = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startForeground(NOTIF_ID, buildNotification())

        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            Log.w(TAG, "AudioPlaybackCapture требует Android 10+")
            stopSelf()
            return START_NOT_STICKY
        }

        val resultCode = intent?.getIntExtra(EXTRA_RESULT_CODE, 0) ?: 0
        val data = intent?.getParcelableExtra<Intent>(EXTRA_RESULT_DATA)
        if (intent?.action == ACTION_STOP) {
            stopCapture()
            stopSelf()
            return START_NOT_STICKY
        }

        if (data == null) {
            Log.w(TAG, "нет данных MediaProjection")
            stopSelf()
            return START_NOT_STICKY
        }

        startCapture(resultCode, data)
        return START_STICKY
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun startCapture(resultCode: Int, data: Intent) {
        if (running) return

        val manager = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        val projection = manager.getMediaProjection(resultCode, data) ?: run {
            Log.e(TAG, "MediaProjection не создан")
            stopSelf()
            return
        }
        mediaProjection = projection

        // без этого MediaProjection засыпает при смене конфигурации
        projection.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() {
                stopCapture()
                stopSelf()
            }
        }, null)

        // Захватываем только медиа-звук приложений (плееры, видео, игры).
        // Системные звуки — уведомления, звонки, будильники — не попадают.
        val config = AudioPlaybackCaptureConfiguration.Builder(projection)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
            .addMatchingUsage(AudioAttributes.USAGE_GAME)
            .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
            .excludeUid(applicationInfo.uid)
            .build()

        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(SAMPLE_RATE)
            .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
            .build()

        val rec = AudioRecord.Builder()
            .setAudioFormat(format)
            .setAudioPlaybackCaptureConfig(config)
            .build()

        if (rec.state != AudioRecord.STATE_INITIALIZED) {
            Log.e(TAG, "AudioRecord не инициализирован (захват запрещён?)")
            rec.release()
            stopSelf()
            return
        }

        record = rec
        val handle = AudioBridge.nativeCreate(SAMPLE_RATE, 0.35f, 0.12f)
        if (handle == 0L) {
            Log.e(TAG, "не удалось создать анализатор")
            rec.release()
            stopSelf()
            return
        }
        AudioBridge.currentHandle = handle

        running = true
        rec.startRecording()
        Log.i(TAG, "capture started sr=$SAMPLE_RATE ch=$CHANNELS uid=${applicationInfo.uid}")

        worker = thread(name = "wallgen-audio", isDaemon = true) {
            val buffer = ShortArray(BUFFER_SAMPLES)
            var frames = 0
            while (running) {
                val read = rec.read(buffer, 0, buffer.size)
                if (read > 0) {
                    frames += read / CHANNELS
                    if (frames / (SAMPLE_RATE / (CHANNELS)) > 0 && frames % (SAMPLE_RATE * 2) < read) {
                        val spec = AudioBridge.nativeSpectrum(handle)
                        Log.i(TAG, "level=%.2f bass=%.2f beat=%.2f".format(spec[3], spec[0], spec[4]))
                    }
                    AudioBridge.nativeFeed(handle, buffer, CHANNELS)
                } else if (read < 0) {
                    Log.w(TAG, "read error: $read")
                    break
                }
            }
        }
    }

    private fun stopCapture() {
        running = false
        worker?.join(500)
        worker = null

        runCatching { record?.stop() }
        runCatching { record?.release() }
        record = null

        val handle = AudioBridge.currentHandle
        if (handle != 0L) {
            AudioBridge.nativeDestroy(handle)
            AudioBridge.currentHandle = 0L
        }

        runCatching { mediaProjection?.stop() }
        mediaProjection = null
    }

    override fun onDestroy() {
        stopCapture()
        runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
        super.onDestroy()
    }

    /** Слушаем ли сейчас звук приложений. */
    fun isRunning(): Boolean = running

    private fun buildNotification(): Notification {
        val channelId = "wallgen_audio"
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                channelId,
                "Реакция на музыку",
                NotificationManager.IMPORTANCE_LOW,
            )
            nm.createNotificationChannel(channel)
        }

        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, channelId)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }

        return builder
            .setContentTitle("wallgen: реагирует на музыку")
            .setContentText("Захват системного звука активен")
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setOngoing(true)
            .build()
    }

    companion object {
        private const val TAG = "wallgen-audio"
        private const val NOTIF_ID = 42
        private const val SAMPLE_RATE = 48000
        private const val CHANNELS = 2
        private const val BUFFER_SAMPLES = 2048

        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_RESULT_DATA = "result_data"
        const val ACTION_STOP = "com.wallgen.live.STOP_AUDIO"

        fun startIntent(context: Context, resultCode: Int, data: Intent): Intent =
            Intent(context, AudioCaptureService::class.java)
                .putExtra(EXTRA_RESULT_CODE, resultCode)
                .putExtra(EXTRA_RESULT_DATA, data)

        fun stopIntent(context: Context): Intent =
            Intent(context, AudioCaptureService::class.java).setAction(ACTION_STOP)
    }
}

package com.wallgen.live

import android.app.Activity
import android.app.AlertDialog
import android.app.WallpaperManager
import android.content.ComponentName
import android.content.Intent
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.Switch
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity

/**
 * Настройки обоев: выбор шаблона, включение реакции на музыку,
 * запуск предпросмотра и установка обоев.
 */
class SettingsActivity : AppCompatActivity() {

    private lateinit var templates: List<Pair<String, String>>
    private lateinit var adapter: ArrayAdapter<String>
    private lateinit var status: TextView

    private val projectionRequest = registerForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == Activity.RESULT_OK && result.data != null) {
            val intent = AudioCaptureService.startIntent(this, result.resultCode, result.data!!)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                startForegroundService(intent)
            } else {
                startService(intent)
            }
            status.text = "Захват звука включён. Включите музыку в любом плеере."
        } else {
            status.text = "Разрешение на захват звука не выдано."
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(48, 48, 48, 48)
        }

        val title = TextView(this).apply {
            text = "wallgen"
            textSize = 28f
        }
        root.addView(title)

        val hint = TextView(this).apply {
            text = "Выберите шаблон, затем установите обои."
            textSize = 14f
            setPadding(0, 12, 0, 24)
        }
        root.addView(hint)

        templates = RecipeStore.templates(this)
        val current = RecipeStore.selected(this)
        val labels = templates.map { (slug, name) -> "$name  ($slug)" }
        adapter = ArrayAdapter(this, android.R.layout.simple_list_item_single_choice, labels)

        val list = ListView(this).apply {
            adapter = this@SettingsActivity.adapter
            choiceMode = ListView.CHOICE_MODE_SINGLE
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f,
            )
            setOnItemClickListener { _, _, position, _ ->
                val (slug, name) = templates[position]
                RecipeStore.select(this@SettingsActivity, slug)
                status.text = "Выбран шаблон: $name"
                applyWallpaper()
            }
        }
        root.addView(list)

        val index = templates.indexOfFirst { it.first == current }
        if (index >= 0) list.setItemChecked(index, true)

        val audioSwitch = Switch(this).apply {
            text = "Реакция на музыку (системный звук)"
            isChecked = RecipeStore.audioEnabled(this@SettingsActivity)
            setOnCheckedChangeListener { _, checked ->
                RecipeStore.setAudioEnabled(this@SettingsActivity, checked)
                if (checked) requestAudioCapture() else stopAudioCapture()
            }
        }
        root.addView(audioSwitch)

        status = TextView(this).apply {
            text = "Готово"
            textSize = 13f
            setPadding(0, 16, 0, 16)
        }
        root.addView(status)

        val preview = Button(this).apply {
            text = "Предпросмотр"
            setOnClickListener {
                val intent = Intent(WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER).apply {
                    putExtra(
                        WallpaperManager.EXTRA_LIVE_WALLPAPER_COMPONENT,
                        ComponentName(
                            this@SettingsActivity,
                            WallgenWallpaperService::class.java,
                        ),
                    )
                }
                startActivity(intent)
            }
        }
        root.addView(preview)

        val setBtn = Button(this).apply {
            text = "Установить обои"
            setOnClickListener { applyWallpaper() }
        }
        root.addView(setBtn)

        val help = Button(this).apply {
            text = "Как это работает"
            setOnClickListener {
                AlertDialog.Builder(this@SettingsActivity)
                    .setTitle("Живые обои wallgen")
                    .setMessage(
                        """
                        Шаблонов: ${templates.size}

                        • Обои рисуются на GPU (wgpu → Vulkan).
                        • Реакция на музыку берёт системный звук любого плеера
                          (Android 10+). Некоторые приложения запрещают захват —
                          это ограничение системы.
                        • При выключенном экране и когда обои не видны
                          отрисовка приостанавливается для экономии батареи.

                        Чтобы остановить музыку: выключите переключатель.
                        """.trimIndent()
                    )
                    .setPositiveButton("Понятно", null)
                    .show()
            }
        }
        root.addView(help)

        setContentView(root)
    }

    private fun applyWallpaper() {
        val component = ComponentName(this, WallgenWallpaperService::class.java)
        val intent = Intent(WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER).apply {
            putExtra(WallpaperManager.EXTRA_LIVE_WALLPAPER_COMPONENT, component)
        }
        runCatching { startActivity(intent) }
            .onFailure { status.text = "Не удалось открыть выбор обоев: ${it.message}" }
    }

    private fun requestAudioCapture() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            status.text = "Захват системного звука требует Android 10+"
            return
        }
        val manager = getSystemService(MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        projectionRequest.launch(manager.createScreenCaptureIntent())
    }

    private fun stopAudioCapture() {
        startService(AudioCaptureService.stopIntent(this))
        status.text = "Захват звука выключен."
    }
}

package com.wallgen.live

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.recyclerview.widget.GridLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.button.MaterialButton
import com.google.android.material.card.MaterialCardView
import com.google.android.material.chip.Chip
import com.google.android.material.chip.ChipGroup
import com.google.android.material.materialswitch.MaterialSwitch
import com.google.android.material.slider.Slider
import com.google.android.material.tabs.TabLayout
import java.util.concurrent.Executors

/**
 * Главный экран: живой предпросмотр, галерея шаблонов и полная настройка.
 *
 * Одно и то же приложение умеет:
 * - поставить статичную картинку на рабочий стол;
 * - запустить живые обои с музыкой;
 * - сохранить PNG в галерею.
 */
class SettingsActivity : AppCompatActivity() {

    private lateinit var preview: PreviewView
    private lateinit var previewCard: MaterialCardView
    private lateinit var fpsLabel: TextView
    private lateinit var templatesView: RecyclerView
    private lateinit var settingsScroll: View
    private lateinit var audioSwitch: MaterialSwitch
    private lateinit var statusLabel: TextView

    private lateinit var gridAdapter: TemplateAdapter
    private lateinit var thumbnails: ThumbnailLoader
    private lateinit var templates: List<Template>

    private var recipe = WallRecipe()
    private var templateSlug: String? = null
    private val io = Executors.newSingleThreadExecutor()

    private var audioCapture: AudioCaptureService? = null

    private val projectionLauncher = registerForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == Activity.RESULT_OK && result.data != null) {
            val intent = AudioCaptureService.startIntent(this, result.resultCode, result.data!!)
            ContextCompat.startForegroundService(this, intent)
            recipe = recipe.copy()
            WallStore.setAudioEnabled(this, true)
            // даём сервису создать анализатор, затем привязываем к превью
            audioSwitch.postDelayed({ attachAudioToPreview() }, 600)
            toast("Захват звука из приложений включён")
        } else {
            audioSwitch.isChecked = false
            WallStore.setAudioEnabled(this, false)
            toast("Разрешение на захват звука не выдано")
        }
    }

    private val recipeChanged = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            // обои перезапущены — ничего делать не нужно
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        templates = Catalog.templates(this)
        recipe = WallStore.recipe(this)
        templateSlug = WallStore.template(this)
        thumbnails = ThumbnailLoader(this)

        buildUi()
        selectInitialTemplate()
        requestNotificationPermission()

        // галерею наполняем после того, как показался первый кадр —
        // иначе старт выглядит зависшим на медленных GPU
        preview.postDelayed({ gridAdapter.notifyDataSetChanged() }, 400)
    }

    override fun onResume() {
        super.onResume()
        val filter = IntentFilter(WallStore.ACTION_RECIPE_CHANGED)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(recipeChanged, filter, RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(recipeChanged, filter)
        }
        audioSwitch.isChecked = WallStore.audioEnabled(this)
    }

    override fun onPause() {
        runCatching { unregisterReceiver(recipeChanged) }
        super.onPause()
    }

    override fun onDestroy() {
        thumbnails.shutdown()
        io.shutdownNow()
        super.onDestroy()
    }

    // ------------------------------------------------------------ интерфейс

    private fun buildUi() {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#0E0E12"))
        }
        val pad = dp(16)

        // заголовок
        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(pad, dp(14), pad, dp(8))
        }
        header.addView(TextView(this).apply {
            text = "wallgen"
            setTextColor(Color.WHITE)
            textSize = 22f
            typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        }, LL(0, WRAP, 1f))

        fpsLabel = TextView(this).apply {
            text = "—"
            setTextColor(Color.parseColor("#8A8A99"))
            textSize = 12f
        }
        header.addView(fpsLabel)
        root.addView(header)

        // карточка предпросмотра
        previewCard = MaterialCardView(this).apply {
            radius = dp(20).toFloat()
            strokeWidth = dp(1)
            strokeColor = Color.parseColor("#26262E")
            cardElevation = dp(6).toFloat()
            setCardBackgroundColor(Color.BLACK)
        }
        preview = PreviewView(this)
        preview.onFps = { fps -> fpsLabel.text = "$fps fps" }
        preview.addOnLayoutChangeListener { _, left, top, right, bottom, _, _, _, _ ->
            preview.setFrameSize(right - left, bottom - top)
        }
        previewCard.addView(
            preview,
            FrameLayout.LayoutParams(MATCH, MATCH),
        )
        root.addView(
            previewCard,
            LinearLayout.LayoutParams(MATCH, 0, 0f).apply {
                val screen = WallpaperSetup.screen(this@SettingsActivity)
                val w = resources.displayMetrics.widthPixels - pad * 2
                val h = (w.toFloat() * screen.height / screen.width).toInt()
                height = minOf(h, (screen.height * 0.42f).toInt())
                setMargins(pad, 0, pad, dp(10))
            }
        )

        // вкладки
        val tabs = TabLayout(this).apply {
            setSelectedTabIndicatorColor(Color.parseColor("#7B68EE"))
            setTabTextColors(
                Color.parseColor("#8A8A99"),
                Color.WHITE,
            )
            addTab(newTab().setText("Шаблоны"))
            addTab(newTab().setText("Настройка"))
        }
        root.addView(tabs, LinearLayout.LayoutParams(MATCH, WRAP))

        // контент
        val content = FrameLayout(this)
        root.addView(content, LinearLayout.LayoutParams(MATCH, 0, 1f))

        templatesView = RecyclerView(this).apply {
            layoutManager = GridLayoutManager(this@SettingsActivity, 3)
            setPadding(dp(10), dp(10), dp(10), dp(10))
            clipToPadding = false
            setBackgroundColor(Color.parseColor("#0E0E12"))
        }
        gridAdapter = TemplateAdapter(this, templates, thumbnails) { template ->
            applyTemplate(template)
        }
        templatesView.adapter = gridAdapter
        content.addView(templatesView, FrameLayout.LayoutParams(MATCH, MATCH))

        settingsScroll = buildSettings()
        content.addView(settingsScroll, FrameLayout.LayoutParams(MATCH, MATCH))

        tabs.addOnTabSelectedListener(object : TabLayout.OnTabSelectedListener {
            override fun onTabSelected(tab: TabLayout.Tab) {
                val templatesTab = tab.position == 0
                templatesView.visibility = if (templatesTab) View.VISIBLE else View.GONE
                settingsScroll.visibility = if (templatesTab) View.GONE else View.VISIBLE
            }
            override fun onTabUnselected(tab: TabLayout.Tab) = Unit
            override fun onTabReselected(tab: TabLayout.Tab) = Unit
        })
        settingsScroll.visibility = View.GONE

        // нижняя панель
        val bottom = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, dp(8), pad, dp(12))
        }
        audioSwitch = MaterialSwitch(this).apply {
            text = "Реагировать на музыку приложений"
            setTextColor(Color.parseColor("#C8C8D4"))
            textSize = 13f
            isChecked = WallStore.audioEnabled(this@SettingsActivity)
            setOnCheckedChangeListener { _, checked -> onAudioToggled(checked) }
        }
        bottom.addView(audioSwitch)

        statusLabel = TextView(this).apply {
            text = ""
            setTextColor(Color.parseColor("#8A8A99"))
            textSize = 11f
            setPadding(0, dp(2), 0, dp(6))
        }
        bottom.addView(statusLabel)

        val buttons = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
        }
        buttons.addView(actionButton("Статичные обои") { applyStaticWallpaper() }, LL(0, WRAP, 1f))
        buttons.addView(actionButton("Живые обои") { applyLiveWallpaper() }, LL(0, WRAP, 1f))
        buttons.addView(actionButton("PNG") { savePng() }, LL(0, WRAP, 1f))
        bottom.addView(buttons)

        root.addView(bottom)
        setContentView(root)
    }

    private fun buildSettings(): View {
        val scroll = android.widget.ScrollView(this)
        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(4), dp(16), dp(20))
        }

        // --- генератор
        box.addView(sectionHeader("Генератор"))
        val generators = Catalog.generators(this).keys.toList()
        val genRow = ChipGroup(this).apply { isSingleLine = false }
        for (gen in generators) {
            genRow.addView(Chip(this).apply {
                text = gen
                isCheckable = true
                isChecked = gen == recipe.generator
                setOnClickListener {
                    recipe.generator = gen
                    recipe.variant = 0
                    rebuildVariants()
                    commitRecipe()
                }
            })
        }
        box.addView(genRow)
        variantRow = ChipGroup(this).apply { isSingleLine = false }
        box.addView(variantRow)

        // --- параметры
        box.addView(sectionHeader("Форма"))
        addSlider(box, "Масштаб", 0.2f, 3f, recipe.scale) { v ->
            recipe.scale = v; commitRecipe()
        }
        addSlider(box, "Искажение", 0f, 2f, recipe.warp) { v ->
            recipe.warp = v; commitRecipe()
        }
        addSlider(box, "Слои / плотность", 1f, 24f, recipe.bands) { v ->
            recipe.bands = v; commitRecipe()
        }
        addSlider(box, "Глянец", 0f, 1f, recipe.gloss) { v ->
            recipe.gloss = v; commitRecipe()
        }
        addSlider(box, "Детализация", 1f, 7f, recipe.detail) { v ->
            recipe.detail = v; commitRecipe()
        }
        addSlider(box, "Контраст", 0.5f, 2f, recipe.contrast) { v ->
            recipe.contrast = v; commitRecipe()
        }

        // --- цвет
        box.addView(sectionHeader("Цвет"))
        val palettes = Catalog.palettes(this)
        val palRow = ChipGroup(this).apply { isSingleLine = false }
        for ((name, colors) in palettes) {
            palRow.addView(Chip(this).apply {
                text = name
                isCheckable = true
                isChecked = name == recipe.palette && recipe.customColors.isBlank()
                setOnClickListener {
                    recipe.palette = name
                    recipe.customColors = ""
                    rebuildPaletteChips()
                    commitRecipe()
                }
            })
        }
        paletteRow = palRow
        box.addView(palRow)
        swatchRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(4), 0, dp(8))
        }
        box.addView(swatchRow)
        rebuildPaletteChips()

        // --- эффекты
        box.addView(sectionHeader("Эффекты"))
        addSlider(box, "Размытие", 0f, 120f, recipe.blur) { v ->
            recipe.blur = v; commitRecipe()
        }
        addSlider(box, "Зерно", 0f, 0.3f, recipe.noise) { v ->
            recipe.noise = v; commitRecipe()
        }
        addSlider(box, "Виньетка", 0f, 1f, recipe.vignette) { v ->
            recipe.vignette = v; commitRecipe()
        }
        addSlider(box, "Свечение", 0f, 1.5f, recipe.bloom) { v ->
            recipe.bloom = v; commitRecipe()
        }
        addSlider(box, "Насыщенность", 0f, 2f, recipe.saturation) { v ->
            recipe.saturation = v; commitRecipe()
        }
        addSlider(box, "Яркость", 0.3f, 2f, recipe.brightness) { v ->
            recipe.brightness = v; commitRecipe()
        }

        // --- прочее
        box.addView(sectionHeader("Прочее"))
        val seedRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        seedRow.addView(TextView(this).apply {
            text = "Сид: ${recipe.seed}"
            setTextColor(Color.parseColor("#C8C8D4"))
            textSize = 14f
        }.also { seedLabel = it }, LL(0, WRAP, 1f))
        seedRow.addView(actionButton("Другой") {
            recipe.seed = (System.nanoTime() and 0x7fffffff).toInt()
            seedLabel.text = "Сид: ${recipe.seed}"
            commitRecipe()
        })
        box.addView(seedRow)

        addSlider(box, "Скорость анимации", 0f, 3f, recipe.speed) { v ->
            recipe.speed = v; commitRecipe()
        }

        scroll.addView(box)
        return scroll
    }

    private lateinit var variantRow: ChipGroup
    private lateinit var paletteRow: ChipGroup
    private lateinit var swatchRow: LinearLayout
    private lateinit var seedLabel: TextView

    private fun rebuildVariants() {
        variantRow.removeAllViews()
        val variants = Catalog.generators(this)[recipe.generator] ?: emptyList()
        for ((i, name) in variants.withIndex()) {
            variantRow.addView(Chip(this).apply {
                text = name
                isCheckable = true
                isChecked = i == recipe.variant
                setOnClickListener {
                    recipe.variant = i
                    rebuildVariants()
                    commitRecipe()
                }
            })
        }
    }

    private fun rebuildPaletteChips() {
        val palettes = Catalog.palettes(this)
        for (i in 0 until paletteRow.childCount) {
            val chip = paletteRow.getChildAt(i) as Chip
            chip.isChecked = chip.text == recipe.palette && recipe.customColors.isBlank()
        }
        swatchRow.removeAllViews()
        val colors = palettes[recipe.palette] ?: return
        for (hex in colors) {
            swatchRow.addView(View(this).apply {
                background = GradientDrawable().apply {
                    cornerRadius = dp(4).toFloat()
                    setColor(runCatching { Color.parseColor(hex) }.getOrDefault(Color.GRAY))
                }
            }, LinearLayout.LayoutParams(0, dp(22), 1f).apply { marginEnd = dp(4) })
        }
    }

    private fun addSlider(
        parent: LinearLayout,
        title: String,
        from: Float,
        to: Float,
        value: Float,
        onChange: (Float) -> Unit,
    ) {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, dp(2), 0, 0)
        }
        val label = TextView(this).apply {
            text = "$title: ${fmt(value)}"
            setTextColor(Color.parseColor("#C8C8D4"))
            textSize = 13f
        }
        val step = if (to - from > 10f) 0.5f else 0.01f
        // значение обязано попадать в сетку шага, иначе Material падает
        val snapped = (Math.round((value.coerceIn(from, to) - from) / step) * step + from)
            .coerceIn(from, to)
        val slider = Slider(this).apply {
            valueFrom = from
            valueTo = to
            this.value = snapped
            stepSize = step
            addOnChangeListener { _, v, _ ->
                label.text = "$title: ${fmt(v)}"
                onChange(v)
            }
        }
        row.addView(label)
        row.addView(slider)
        parent.addView(row)
    }

    private fun sectionHeader(title: String): TextView = TextView(this).apply {
        text = title.uppercase()
        setTextColor(Color.parseColor("#7B68EE"))
        textSize = 11f
        letterSpacing = 0.08f
        setPadding(0, dp(16), 0, dp(6))
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    }

    private fun actionButton(text: String, onClick: () -> Unit): MaterialButton =
        MaterialButton(this).apply {
            this.text = text
            textSize = 13f
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.parseColor("#2A2A38"))
            cornerRadius = dp(14)
            setOnClickListener { onClick() }
            minWidth = 0
            minHeight = dp(44)
        }

    // ------------------------------------------------------------ логика

    private fun selectInitialTemplate() {
        val slug = templateSlug
        val template = templates.firstOrNull { it.slug == slug } ?: templates.firstOrNull()
        if (template != null) {
            applyTemplate(template)
        } else {
            updatePreview()
        }
    }

    private fun applyTemplate(template: Template) {
        recipe = template.recipe.copy()
        templateSlug = template.slug
        WallStore.save(this, recipe, templateSlug)
        statusLabel.text = "Шаблон: ${template.name}"
        rebuildVariantChipsOnly()
        updatePreview()
    }

    /** Пересобрать чипы вариантов без пересоздания всего экрана. */
    private fun rebuildVariantChipsOnly() {
        if (::variantRow.isInitialized) rebuildVariants()
        if (::paletteRow.isInitialized) rebuildPaletteChips()
        if (::seedLabel.isInitialized) seedLabel.text = "Сид: ${recipe.seed}"
    }

    private fun commitRecipe() {
        WallStore.save(this, recipe, templateSlug)
        updatePreview()
    }

    private fun updatePreview() {
        val screen = WallpaperSetup.screen(this)
        val audio = WallStore.audioEnabled(this)
        preview.setRecipe(recipe.toToml(screen.width, screen.height, audio))
    }

    private fun onAudioToggled(checked: Boolean) {
        WallStore.setAudioEnabled(this, checked)
        if (checked) {
            requestAudioCapture()
        } else {
            stopAudioCapture()
        }
        updatePreview()
    }

    private fun requestAudioCapture() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            toast("Захват звука приложений требует Android 10+")
            audioSwitch.isChecked = false
            return
        }
        val manager = getSystemService(MEDIA_PROJECTION_SERVICE)
            as android.media.projection.MediaProjectionManager
        projectionLauncher.launch(manager.createScreenCaptureIntent())
    }

    private fun attachAudioToPreview() {
        val handle = AudioBridge.currentHandle
        preview.setAudioCapture(handle)
        if (handle != 0L) {
            statusLabel.text = "Слушаю звук приложений"
        } else {
            statusLabel.text = "Звук пока недоступен"
        }
    }

    private fun stopAudioCapture() {
        // останавливаем обычным stopService: запуск FGS без MediaProjection даёт SecurityException
        stopService(Intent(this, AudioCaptureService::class.java))
        preview.setAudioCapture(0L)
        statusLabel.text = "Захват звука выключен"
    }

    private fun applyStaticWallpaper() {
        statusLabel.text = "Рендер статичных обоев…"
        val snapshot = recipe.copy()
        io.execute {
            val bitmap = WallpaperSetup.render(this, snapshot, 1.0f)
            if (bitmap == null) {
                runOnUiThread { statusLabel.text = "Не удалось отрисовать" }
                return@execute
            }
            val ok = WallpaperSetup.setStatic(this, bitmap)
            val size = "${bitmap.width}x${bitmap.height}"
            runOnUiThread {
                statusLabel.text = if (ok) {
                    "Статичные обои установлены ($size)"
                } else {
                    "Не удалось установить обои ($size)"
                }
            }
        }
    }

    private fun applyLiveWallpaper() {
        WallStore.save(this, recipe, templateSlug)
        WallStore.notifyWallpaperChanged(this)
        if (!WallStore.audioEnabled(this)) {
            statusLabel.text = "Живые обои: включите звук переключателем ниже"
        } else {
            statusLabel.text = "Живые обои запущены"
        }
        WallpaperSetup.openLivePicker(this)
    }

    private fun savePng() {
        statusLabel.text = "Сохраняю PNG…"
        val snapshot = recipe.copy()
        io.execute {
            val bitmap = WallpaperSetup.render(this, snapshot, 1.0f)
            val uri = bitmap?.let {
                WallpaperSetup.saveToGallery(this, it, "wallgen-${recipe.generator}-${recipe.seed}.png")
            }
            runOnUiThread {
                statusLabel.text = if (uri != null) {
                    "Сохранено в галерею: Pictures/wallgen"
                } else {
                    "Не удалось сохранить"
                }
            }
        }
    }

    private fun requestNotificationPermission() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            if (checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                != PackageManager.PERMISSION_GRANTED
            ) {
                requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 7)
            }
        }
    }

    private fun toast(message: String) {
        Toast.makeText(this, message, Toast.LENGTH_SHORT).show()
    }

    private fun fmt(v: Float): String {
        val r = Math.round(v * 100f) / 100f
        return if (r == r.toInt().toFloat()) r.toInt().toString() else r.toString()
    }

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private fun LL(w: Int, h: Int, weight: Float) =
        LinearLayout.LayoutParams(w, h, weight).apply {
            if (weight > 0f) marginEnd = dp(6)
        }

    // ------------------------------------------------------------ адаптер

    private class TemplateAdapter(
        private val activity: SettingsActivity,
        private val items: List<Template>,
        private val thumbs: ThumbnailLoader,
        private val onPick: (Template) -> Unit,
    ) : RecyclerView.Adapter<TemplateAdapter.Holder>() {

        class Holder(val view: FrameLayout, val image: ImageView, val title: TextView) :
            RecyclerView.ViewHolder(view)

        override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
            val card = MaterialCardView(parent.context).apply {
                radius = activity.dp(14).toFloat()
                strokeWidth = activity.dp(1)
                strokeColor = Color.parseColor("#26262E")
                setCardBackgroundColor(Color.parseColor("#15151C"))
            }
            val box = FrameLayout(parent.context)
            val image = ImageView(parent.context).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                setBackgroundColor(Color.parseColor("#15151C"))
            }
            box.addView(image, FrameLayout.LayoutParams(MATCH, MATCH))

            val title = TextView(parent.context).apply {
                setTextColor(Color.parseColor("#C8C8D4"))
                textSize = 10f
                setPadding(activity.dp(6), activity.dp(4), activity.dp(6), activity.dp(6))
                maxLines = 2
            }
            box.addView(
                title,
                FrameLayout.LayoutParams(MATCH, WRAP, Gravity.BOTTOM),
            )
            card.addView(box)
            card.layoutParams = RecyclerView.LayoutParams(
                (activity.resources.displayMetrics.widthPixels / 3) - activity.dp(12),
                (activity.resources.displayMetrics.widthPixels / 3) * 4 / 3,
            ).apply { setMargins(activity.dp(4), activity.dp(4), activity.dp(4), activity.dp(4)) }

            return Holder(card, image, title)
        }

        override fun onBindViewHolder(holder: Holder, position: Int) {
            val item = items[position]
            holder.title.text = item.name
            val cached = thumbs.cached(item.slug)
            if (cached != null) {
                holder.image.setImageBitmap(cached)
            } else {
                holder.image.setImageBitmap(null)
                thumbs.load(item.slug, item.recipe) { bmp ->
                    if (holder.bindingAdapterPosition == position) {
                        holder.image.setImageBitmap(bmp)
                    }
                }
            }
            holder.view.setOnClickListener { onPick(item) }
        }

        override fun getItemCount(): Int = items.size

        companion object {
            const val MATCH = ViewGroup.LayoutParams.MATCH_PARENT
            const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT
        }
    }

    companion object {
        private const val MATCH = ViewGroup.LayoutParams.MATCH_PARENT
        private const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT
    }
}

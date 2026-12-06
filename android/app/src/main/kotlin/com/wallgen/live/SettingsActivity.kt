package com.wallgen.live

import android.app.Activity
import android.app.ActivityManager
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
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Spinner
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
 *
 * Настройки повторяют десктопный редактор целиком: генератор, форма, цвет,
 * эффекты, звук, энергосбережение и правила питания.
 */
class SettingsActivity : AppCompatActivity() {

    private lateinit var preview: PreviewView
    private lateinit var previewCard: MaterialCardView
    private lateinit var fpsLabel: TextView
    private lateinit var templatesView: RecyclerView
    private lateinit var settingsHost: LinearLayout
    private lateinit var settingsTabs: TabLayout
    private lateinit var settingsPages: FrameLayout
    private lateinit var statusLabel: TextView
    private lateinit var audioSwitch: MaterialSwitch

    private lateinit var gridAdapter: TemplateAdapter
    private lateinit var thumbnails: ThumbnailLoader
    private lateinit var templates: List<Template>

    private var recipe = WallRecipe()
    private var templateSlug: String? = null
    private val io = Executors.newSingleThreadExecutor()
    private val ui = Handler(Looper.getMainLooper())

    private var pendingCommit: Runnable? = null
    private var pendingNotify: Runnable? = null

    private val projectionLauncher = registerForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == Activity.RESULT_OK && result.data != null) {
            val intent = AudioCaptureService.startIntent(this, result.resultCode, result.data!!)
            ContextCompat.startForegroundService(this, intent)
            WallStore.setAudioEnabled(this, true)
            recipe = recipe.copy(audioEnabled = true)
            audioSwitch.postDelayed({ attachAudioToPreview() }, 600)
            toast(getString(R.string.audio_enabled))
        } else {
            audioSwitch.isChecked = false
            WallStore.setAudioEnabled(this, false)
            toast(getString(R.string.audio_denied))
        }
    }

    private val recipeChanged = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) = Unit
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        templates = Catalog.templates(this)
        val firstRun = !hasSavedRecipe()
        recipe = WallStore.recipe(this)
        if (firstRun) {
            recipe = recipe.withPreset(devicePreset())
            WallStore.save(this, recipe, null)
        }
        templateSlug = WallStore.template(this)

        val lowMemory = isLowRam()
        WallStore.setLowMemory(this, lowMemory)
        WallgenNative.nativeSetLowMemory(lowMemory)

        thumbnails = ThumbnailLoader(this)
        buildUi()
        applyQualityToPreview(lowMemory)
        selectInitialTemplate()
        requestNotificationPermission()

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
        preview.setActive(true)
    }

    override fun onPause() {
        runCatching { unregisterReceiver(recipeChanged) }
        preview.setActive(false)
        super.onPause()
    }

    override fun onDestroy() {
        thumbnails.shutdown()
        io.shutdownNow()
        ui.removeCallbacksAndMessages(null)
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
            text = getString(R.string.app_name)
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
        previewCard.addView(preview, FrameLayout.LayoutParams(MATCH, MATCH))
        root.addView(previewCard, previewLayoutParams(full = true))

        // вкладки
        val tabs = TabLayout(this).apply {
            setSelectedTabIndicatorColor(Color.parseColor("#7B68EE"))
            setTabTextColors(Color.parseColor("#8A8A99"), Color.WHITE)
            addTab(newTab().setText(getString(R.string.tab_templates)))
            addTab(newTab().setText(getString(R.string.tab_settings)))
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

        settingsHost = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }
        settingsTabs = TabLayout(this).apply {
            setSelectedTabIndicatorColor(Color.parseColor("#9D8CFF"))
            setTabTextColors(Color.parseColor("#8A8A99"), Color.WHITE)
            tabMode = TabLayout.MODE_SCROLLABLE
            addTab(newTab().setText(getString(R.string.subtab_appearance)))
            addTab(newTab().setText(getString(R.string.subtab_effects)))
            addTab(newTab().setText(getString(R.string.subtab_audio)))
            addTab(newTab().setText(getString(R.string.subtab_power)))
        }
        settingsHost.addView(settingsTabs, LinearLayout.LayoutParams(MATCH, WRAP))
        settingsPages = FrameLayout(this)
        settingsHost.addView(settingsPages, LinearLayout.LayoutParams(MATCH, 0, 1f))

        content.addView(settingsHost, FrameLayout.LayoutParams(MATCH, MATCH))
        settingsHost.visibility = View.GONE

        rebuildSettings()

        tabs.addOnTabSelectedListener(object : TabLayout.OnTabSelectedListener {
            override fun onTabSelected(tab: TabLayout.Tab) {
                val templatesTab = tab.position == 0
                templatesView.visibility = if (templatesTab) View.VISIBLE else View.GONE
                settingsHost.visibility = if (templatesTab) View.GONE else View.VISIBLE
                // на вкладке настроек превью компактнее — место нужно списку
                previewCard.layoutParams = previewLayoutParams(full = templatesTab)
            }
            override fun onTabUnselected(tab: TabLayout.Tab) = Unit
            override fun onTabReselected(tab: TabLayout.Tab) = Unit
        })

        settingsTabs.addOnTabSelectedListener(object : TabLayout.OnTabSelectedListener {
            override fun onTabSelected(tab: TabLayout.Tab) = showSettingsPage(tab.position)
            override fun onTabUnselected(tab: TabLayout.Tab) = Unit
            override fun onTabReselected(tab: TabLayout.Tab) = Unit
        })

        // нижняя панель
        val bottom = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, dp(8), pad, dp(12))
        }
        audioSwitch = MaterialSwitch(this).apply {
            text = getString(R.string.audio_switch)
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
        buttons.addView(actionButton(getString(R.string.btn_static)) { applyStaticWallpaper() }, LL(0, WRAP, 1f))
        buttons.addView(actionButton(getString(R.string.btn_live)) { applyLiveWallpaper() }, LL(0, WRAP, 1f))
        buttons.addView(actionButton(getString(R.string.btn_png)) { savePng() }, LL(0, WRAP, 1f))
        bottom.addView(buttons)

        root.addView(bottom)
        setContentView(root)
    }

    /** Параметры карточки превью: полная на «Шаблонах», компактная в «Настройке». */
    private fun previewLayoutParams(full: Boolean): LinearLayout.LayoutParams {
        val pad = dp(16)
        val screen = WallpaperSetup.screen(this)
        val w = resources.displayMetrics.widthPixels - pad * 2
        val h = (w.toFloat() * screen.height / screen.width).toInt()
        val fraction = if (full) 0.40f else 0.22f
        val height = minOf(h, (screen.height * fraction).toInt())
        return LinearLayout.LayoutParams(MATCH, 0).apply {
            this.height = height
            setMargins(pad, 0, pad, dp(10))
        }
    }

    /** Пересобрать все страницы настроек (после смены шаблона, пресета и т.п.). */
    private fun rebuildSettings() {
        val selected = if (::settingsTabs.isInitialized) settingsTabs.selectedTabPosition else 0
        settingsPages.removeAllViews()
        val pages = listOf(
            buildAppearance(),
            buildEffects(),
            buildAudio(),
            buildPower(),
        )
        for (page in pages) {
            settingsPages.addView(page, FrameLayout.LayoutParams(MATCH, MATCH))
        }
        showSettingsPage(if (selected < 0) 0 else selected)
    }

    private fun showSettingsPage(index: Int) {
        for (i in 0 until settingsPages.childCount) {
            settingsPages.getChildAt(i).visibility = if (i == index) View.VISIBLE else View.GONE
        }
    }

    private fun scrollPage(): Pair<ScrollView, LinearLayout> {
        val scroll = ScrollView(this)
        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(4), dp(16), dp(20))
        }
        scroll.addView(box)
        return scroll to box
    }

    // ------------------------------------------------------------ вид

    private fun buildAppearance(): View {
        val (scroll, box) = scrollPage()

        box.addView(sectionHeader(getString(R.string.section_presets)))
        box.addView(presetRow())

        box.addView(sectionHeader(getString(R.string.section_generator)))
        box.addView(generatorRow())
        box.addView(variantRow())

        box.addView(sectionHeader(getString(R.string.section_shape)))
        slider(box, getString(R.string.label_scale), 0.2f, 3f, recipe.scale, 0.01f) {
            recipe.scale = it; commit(80)
        }
        slider(box, getString(R.string.label_warp), 0f, 2f, recipe.warp, 0.01f) {
            recipe.warp = it; commit(80)
        }
        slider(box, getString(R.string.label_bands), 1f, 24f, recipe.bands, 0.5f) {
            recipe.bands = it; commit(80)
        }
        slider(box, getString(R.string.label_gloss), 0f, 1f, recipe.gloss, 0.01f) {
            recipe.gloss = it; commit(80)
        }
        slider(box, getString(R.string.label_detail), 1f, 7f, recipe.detail, 0.1f) {
            recipe.detail = it; commit(80)
        }
        slider(box, getString(R.string.label_contrast), 0.5f, 2f, recipe.contrast, 0.01f) {
            recipe.contrast = it; commit(80)
        }

        box.addView(sectionHeader(getString(R.string.section_color)))
        box.addView(paletteRow())
        box.addView(swatchRow())
        box.addView(customColorsRow())
        switchRow(box, getString(R.string.label_reverse), recipe.reverse) {
            recipe.reverse = it; commit(0); rebuildSettings()
        }

        box.addView(sectionHeader(getString(R.string.section_misc)))
        box.addView(seedRow())
        switchRow(box, getString(R.string.label_animation), recipe.animationEnabled) {
            recipe.animationEnabled = it; commit(0)
        }
        slider(box, getString(R.string.label_speed), 0f, 3f, recipe.speed, 0.01f) {
            recipe.speed = it; commit(80)
        }

        return scroll
    }

    private fun presetRow(): ChipGroup {
        val row = ChipGroup(this).apply { isSingleLine = false }
        val presets = listOf(
            QualityPreset.ECONOMY to R.string.preset_economy,
            QualityPreset.BALANCE to R.string.preset_balance,
            QualityPreset.MAXIMUM to R.string.preset_maximum,
        )
        for ((preset, label) in presets) {
            row.addView(Chip(this).apply {
                text = getString(label)
                isCheckable = true
                isChecked = recipe.preset == preset
                setOnClickListener {
                    recipe = recipe.withPreset(preset)
                    commit(0)
                    rebuildSettings()
                    statusLabel.text = getString(R.string.status_preset, getString(label))
                }
            })
        }
        return row
    }

    private fun generatorRow(): ChipGroup {
        val row = ChipGroup(this).apply { isSingleLine = false }
        for (gen in Catalog.generators(this).keys) {
            row.addView(Chip(this).apply {
                text = gen
                isCheckable = true
                isChecked = gen == recipe.generator
                setOnClickListener {
                    recipe.generator = gen
                    recipe.variant = 0
                    commit(0)
                    rebuildSettings()
                }
            })
        }
        return row
    }

    private fun variantRow(): ChipGroup {
        val row = ChipGroup(this).apply { isSingleLine = false }
        val variants = Catalog.generators(this)[recipe.generator] ?: emptyList()
        for ((i, name) in variants.withIndex()) {
            row.addView(Chip(this).apply {
                text = name
                isCheckable = true
                isChecked = i == recipe.variant
                setOnClickListener {
                    recipe.variant = i
                    commit(0)
                    rebuildSettings()
                }
            })
        }
        return row
    }

    private fun paletteRow(): ChipGroup {
        val row = ChipGroup(this).apply { isSingleLine = false }
        for (name in Catalog.palettes(this).keys) {
            row.addView(Chip(this).apply {
                text = name
                isCheckable = true
                isChecked = name == recipe.palette && recipe.customColors.isBlank()
                setOnClickListener {
                    recipe.palette = name
                    recipe.customColors = ""
                    commit(0)
                    rebuildSettings()
                }
            })
        }
        return row
    }

    private fun swatchRow(): LinearLayout {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(4), 0, dp(8))
        }
        val colors = Catalog.palettes(this)[recipe.palette] ?: emptyList()
        for (hex in colors) {
            row.addView(View(this).apply {
                background = GradientDrawable().apply {
                    cornerRadius = dp(4).toFloat()
                    setColor(runCatching { Color.parseColor(hex) }.getOrDefault(Color.GRAY))
                }
            }, LinearLayout.LayoutParams(0, dp(22), 1f).apply { marginEnd = dp(4) })
        }
        return row
    }

    private fun customColorsRow(): LinearLayout {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, dp(4), 0, 0)
        }
        row.addView(TextView(this).apply {
            text = getString(R.string.label_custom_colors)
            setTextColor(Color.parseColor("#C8C8D4"))
            textSize = 13f
        })
        val input = EditText(this).apply {
            hint = getString(R.string.label_custom_hint)
            setText(recipe.customColors)
            setTextColor(Color.parseColor("#E8E8F0"))
            setHintTextColor(Color.parseColor("#5A5A66"))
            textSize = 13f
            maxLines = 1
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) = Unit
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) = Unit
                override fun afterTextChanged(s: Editable?) {
                    recipe.customColors = s?.toString()?.trim() ?: ""
                    commit(300)
                }
            })
        }
        row.addView(input)
        return row
    }

    private fun seedRow(): LinearLayout {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        row.addView(TextView(this).apply {
            text = "${getString(R.string.label_seed)}: ${recipe.seed}"
            setTextColor(Color.parseColor("#C8C8D4"))
            textSize = 14f
        }, LL(0, WRAP, 1f))
        row.addView(actionButton(getString(R.string.btn_random_seed)) {
            recipe.seed = (System.nanoTime() and 0x7fffffff).toInt()
            commit(0)
            rebuildSettings()
        })
        return row
    }

    // ------------------------------------------------------------ эффекты

    private fun buildEffects(): View {
        val (scroll, box) = scrollPage()
        box.addView(sectionHeader(getString(R.string.section_effects)))
        slider(box, getString(R.string.label_blur), 0f, 120f, recipe.blur, 1f) {
            recipe.blur = it; commit(80)
        }
        slider(box, getString(R.string.label_noise), 0f, 0.3f, recipe.noise, 0.005f) {
            recipe.noise = it; commit(80)
        }
        slider(box, getString(R.string.label_noise_size), 0.5f, 4f, recipe.noiseSize, 0.1f) {
            recipe.noiseSize = it; commit(80)
        }
        slider(box, getString(R.string.label_vignette), 0f, 1f, recipe.vignette, 0.01f) {
            recipe.vignette = it; commit(80)
        }
        slider(box, getString(R.string.label_bloom), 0f, 1.5f, recipe.bloom, 0.01f) {
            recipe.bloom = it; commit(80)
        }
        slider(box, getString(R.string.label_chromatic), 0f, 1f, recipe.chromatic, 0.01f) {
            recipe.chromatic = it; commit(80)
        }
        slider(box, getString(R.string.label_saturation), 0f, 2f, recipe.saturation, 0.01f) {
            recipe.saturation = it; commit(80)
        }
        slider(box, getString(R.string.label_brightness), 0.3f, 2f, recipe.brightness, 0.01f) {
            recipe.brightness = it; commit(80)
        }
        slider(box, getString(R.string.label_hue_shift), -0.5f, 0.5f, recipe.hueShift, 0.01f) {
            recipe.hueShift = it; commit(80)
        }
        switchRow(box, getString(R.string.label_dither), recipe.dither) {
            recipe.dither = it; commit(0)
        }
        return scroll
    }

    // ------------------------------------------------------------ звук

    private fun buildAudio(): View {
        val (scroll, box) = scrollPage()
        box.addView(sectionHeader(getString(R.string.section_audio)))
        // сам переключатель живёт в нижней панели — он нужен на всех вкладках
        box.addView(TextView(this).apply {
            text = getString(R.string.audio_switch)
            setTextColor(Color.parseColor("#8A8A99"))
            textSize = 12f
            setPadding(0, 0, 0, dp(8))
        })
        slider(box, getString(R.string.label_gain), 0.2f, 3f, recipe.audioGain, 0.01f) {
            recipe.audioGain = it; commit(80); pushAudioBehaviour()
        }
        slider(box, getString(R.string.label_attack), 0.01f, 1f, recipe.audioAttack, 0.01f) {
            recipe.audioAttack = it; commit(80); pushAudioBehaviour()
        }
        slider(box, getString(R.string.label_release), 0.01f, 1f, recipe.audioRelease, 0.01f) {
            recipe.audioRelease = it; commit(80); pushAudioBehaviour()
        }
        slider(box, getString(R.string.label_bass_speed), 0f, 1f, recipe.bassSpeed, 0.01f) {
            recipe.bassSpeed = it; commit(80)
        }
        slider(box, getString(R.string.label_beat_flash), 0f, 1f, recipe.beatFlash, 0.01f) {
            recipe.beatFlash = it; commit(80)
        }
        slider(box, getString(R.string.label_treble_detail), 0f, 1f, recipe.trebleDetail, 0.01f) {
            recipe.trebleDetail = it; commit(80)
        }
        switchRow(box, getString(R.string.label_auto_gain), recipe.autoGain) {
            recipe.autoGain = it; commit(0); pushAudioBehaviour()
        }
        return scroll
    }

    // ------------------------------------------------------------ энергия

    private fun buildPower(): View {
        val (scroll, box) = scrollPage()
        box.addView(sectionHeader(getString(R.string.section_power)))
        intSlider(box, getString(R.string.label_fps_active), 5, 120, recipe.fpsActive) {
            recipe.fpsActive = it; commit(80)
        }
        intSlider(box, getString(R.string.label_fps_powersave), 5, 120, recipe.fpsPowersave) {
            recipe.fpsPowersave = it; commit(80)
        }
        intSlider(box, getString(R.string.label_fps_min), 1, 120, recipe.fpsMin) {
            recipe.fpsMin = it; commit(80)
        }
        intSlider(box, getString(R.string.label_fps_max), 10, 240, recipe.fpsMax) {
            recipe.fpsMax = it; commit(80)
        }
        switchRow(box, getString(R.string.label_adaptive), recipe.adaptiveResolution) {
            recipe.adaptiveResolution = it; commit(0)
        }
        slider(box, getString(R.string.label_resolution_scale), 0.4f, 1f, recipe.resolutionScale, 0.05f) {
            recipe.resolutionScale = it; commit(80)
        }
        box.addView(TextView(this).apply {
            text = getString(R.string.power_current_fps, recipe.fpsActive)
            setTextColor(Color.parseColor("#8A8A99"))
            textSize = 11f
            setPadding(0, dp(4), 0, dp(4))
        })

        box.addView(sectionHeader(getString(R.string.label_rules)))
        for ((index, rule) in recipe.rules.withIndex()) {
            box.addView(ruleRow(index, rule))
        }
        box.addView(actionButton(getString(R.string.btn_add_rule)) {
            recipe.rules = recipe.rules + PowerRule()
            commit(0)
            rebuildSettings()
        })
        box.addView(actionButton(getString(R.string.btn_reset_rules)) {
            recipe.rules = WallRecipe.defaultRules()
            commit(0)
            rebuildSettings()
        })
        return scroll
    }

    private fun ruleRow(index: Int, rule: PowerRule): View {
        val card = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(10), dp(8), dp(10), dp(8))
            background = GradientDrawable().apply {
                cornerRadius = dp(12).toFloat()
                setColor(Color.parseColor("#15151C"))
                setStroke(dp(1), Color.parseColor("#26262E"))
            }
        }

        val line1 = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val condition = Spinner(this).apply {
            adapter = spinnerAdapter(R.array.rule_conditions)
            val keys = resources.getStringArray(R.array.rule_condition_keys)
            setSelection(keys.indexOf(rule.condition).coerceAtLeast(0))
            onItemSelected { pos ->
                rule.condition = keys[pos]
                commit(0)
                rebuildSettings()
            }
        }
        line1.addView(condition, LL(0, WRAP, 1f))
        line1.addView(actionButton("✕") {
            recipe.rules = recipe.rules.filterIndexed { i, _ -> i != index }
            commit(0)
            rebuildSettings()
        })
        card.addView(line1)

        val line2 = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val actions = resources.getStringArray(R.array.rule_action_keys)
        val action = Spinner(this).apply {
            adapter = spinnerAdapter(R.array.rule_actions)
            setSelection(actions.indexOf(rule.action).coerceAtLeast(0))
            onItemSelected { pos ->
                rule.action = actions[pos]
                commit(0)
                rebuildSettings()
            }
        }
        line2.addView(action, LL(0, WRAP, 1f))
        card.addView(line2)

        when {
            rule.action == "set_fps" -> {
                intSlider(card, getString(R.string.rule_fps), 1, 240, rule.fps) {
                    rule.fps = it; commit(80)
                }
            }
            rule.condition == "idle" || rule.condition == "silence" -> {
                slider(card, getString(R.string.rule_seconds), 0f, 120f, rule.secs, 1f) {
                    rule.secs = it; commit(80)
                }
            }
        }
        return card
    }

    // ------------------------------------------------------------ помощники UI

    private fun sectionHeader(title: String): TextView = TextView(this).apply {
        text = title.uppercase()
        setTextColor(Color.parseColor("#7B68EE"))
        textSize = 11f
        letterSpacing = 0.08f
        setPadding(0, dp(16), 0, dp(6))
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    }

    private fun slider(
        parent: LinearLayout,
        title: String,
        from: Float,
        to: Float,
        value: Float,
        step: Float,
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
            // Родительский ScrollView перехватывал горизонтальный drag слайдера,
            // из-за чего значение не менялось при касании на части устройств.
            setOnTouchListener { view, event ->
                when (event.actionMasked) {
                    android.view.MotionEvent.ACTION_DOWN,
                    android.view.MotionEvent.ACTION_MOVE ->
                        view.parent.requestDisallowInterceptTouchEvent(true)
                    android.view.MotionEvent.ACTION_UP,
                    android.view.MotionEvent.ACTION_CANCEL ->
                        view.parent.requestDisallowInterceptTouchEvent(false)
                }
                false
            }
        }
        row.addView(label)
        row.addView(slider)
        parent.addView(row)
    }

    private fun intSlider(
        parent: LinearLayout,
        title: String,
        from: Int,
        to: Int,
        value: Int,
        onChange: (Int) -> Unit,
    ) {
        slider(parent, title, from.toFloat(), to.toFloat(), value.toFloat(), 1f) {
            onChange(it.toInt())
        }
    }

    private fun switchRow(
        parent: LinearLayout,
        title: String,
        checked: Boolean,
        onChange: (Boolean) -> Unit,
    ) {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(6), 0, dp(6))
        }
        row.addView(TextView(this).apply {
            text = title
            setTextColor(Color.parseColor("#C8C8D4"))
            textSize = 13f
        }, LL(0, WRAP, 1f))
        row.addView(MaterialSwitch(this).apply {
            isChecked = checked
            setOnCheckedChangeListener { _, value -> onChange(value) }
        })
        parent.addView(row)
    }

    private fun spinnerAdapter(arrayRes: Int): ArrayAdapter<String> =
        ArrayAdapter(this, android.R.layout.simple_spinner_item, resources.getStringArray(arrayRes))
            .apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }

    private fun Spinner.onItemSelected(callback: (Int) -> Unit) {
        onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
            override fun onItemSelected(
                parent: android.widget.AdapterView<*>?,
                view: View?,
                position: Int,
                id: Long,
            ) = callback(position)

            override fun onNothingSelected(parent: android.widget.AdapterView<*>?) = Unit
        }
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

    private fun hasSavedRecipe(): Boolean =
        getSharedPreferences("wallgen", Context.MODE_PRIVATE).contains("recipe_json")

    private fun isLowRam(): Boolean {
        val am = getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        return am.isLowRamDevice || am.memoryClass <= 192
    }

    private fun devicePreset(): QualityPreset {
        val am = getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        return WallRecipe.presetForDevice(am.isLowRamDevice, am.memoryClass)
    }

    private fun applyQualityToPreview(lowMemory: Boolean) {
        if (lowMemory) {
            preview.setQuality(maxSidePx = 300f, fps = 10)
        } else {
            preview.setQuality(maxSidePx = 460f, fps = 15)
        }
    }

    private fun selectInitialTemplate() {
        val slug = templateSlug
        val template = templates.firstOrNull { it.slug == slug } ?: templates.firstOrNull()
        if (template != null && templateSlug == null) {
            // при первом запуске берём шаблон, но сохраняем выбранный пресет
            val preset = recipe.preset
            val quality = recipe
            recipe = template.recipe.copy(
                fpsActive = quality.fpsActive,
                fpsPowersave = quality.fpsPowersave,
                fpsMin = quality.fpsMin,
                fpsMax = quality.fpsMax,
                adaptiveResolution = quality.adaptiveResolution,
                resolutionScale = quality.resolutionScale,
                preset = preset,
            )
            templateSlug = template.slug
            WallStore.save(this, recipe, templateSlug)
            rebuildSettings()
            updatePreview()
        } else {
            updatePreview()
        }
    }

    private fun applyTemplate(template: Template) {
        val quality = recipe
        recipe = template.recipe.copy(
            fpsActive = quality.fpsActive,
            fpsPowersave = quality.fpsPowersave,
            fpsMin = quality.fpsMin,
            fpsMax = quality.fpsMax,
            adaptiveResolution = quality.adaptiveResolution,
            resolutionScale = quality.resolutionScale,
            preset = quality.preset,
            audioEnabled = quality.audioEnabled,
        )
        templateSlug = template.slug
        WallStore.save(this, recipe, templateSlug)
        statusLabel.text = getString(R.string.status_template, template.name)
        rebuildSettings()
        updatePreview()
        scheduleWallpaperNotify()
    }

    /** Сохранить рецепт; [debounceMs] — подождать, пока пользователь отпустит слайдер. */
    private fun commit(debounceMs: Long = 0) {
        pendingCommit?.let { ui.removeCallbacks(it) }
        val r = Runnable {
            WallStore.save(this, recipe, templateSlug)
            updatePreview()
            scheduleWallpaperNotify()
        }
        pendingCommit = r
        ui.postDelayed(r, debounceMs)
    }

    /** Обновить живые обои, но не чаще раза в 350 мс. */
    private fun scheduleWallpaperNotify() {
        pendingNotify?.let { ui.removeCallbacks(it) }
        val r = Runnable { WallStore.notifyWallpaperChanged(this) }
        pendingNotify = r
        ui.postDelayed(r, 350)
    }

    private fun updatePreview() {
        val screen = WallpaperSetup.screen(this)
        val audio = WallStore.audioEnabled(this)
        preview.setRecipe(recipe.toToml(screen.width, screen.height, audio))
    }

    private fun pushAudioBehaviour() {
        val handle = AudioBridge.currentHandle
        if (handle == 0L) return
        runCatching {
            AudioBridge.nativeSetBehaviour(
                handle,
                recipe.audioAttack,
                recipe.audioRelease,
                recipe.autoGain,
                recipe.audioGain,
            )
        }
    }

    private fun onAudioToggled(checked: Boolean) {
        WallStore.setAudioEnabled(this, checked)
        recipe = recipe.copy(audioEnabled = checked)
        if (checked) {
            requestAudioCapture()
        } else {
            stopAudioCapture()
        }
        updatePreview()
    }

    private fun requestAudioCapture() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            toast(getString(R.string.audio_requires_android10))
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
            pushAudioBehaviour()
            statusLabel.text = getString(R.string.audio_listening)
        } else {
            statusLabel.text = getString(R.string.audio_unavailable)
        }
    }

    private fun stopAudioCapture() {
        // останавливаем обычным stopService: запуск FGS без MediaProjection даёт SecurityException
        stopService(Intent(this, AudioCaptureService::class.java))
        preview.setAudioCapture(0L)
        statusLabel.text = getString(R.string.audio_stopped)
    }

    private fun applyStaticWallpaper() {
        statusLabel.text = getString(R.string.status_rendering_static)
        val snapshot = recipe.copy()
        io.execute {
            val bitmap = WallpaperSetup.render(this, snapshot, 1.0f)
            if (bitmap == null) {
                runOnUiThread { statusLabel.text = getString(R.string.status_render_failed) }
                return@execute
            }
            val ok = WallpaperSetup.setStatic(this, bitmap)
            val size = "${bitmap.width}x${bitmap.height}"
            runOnUiThread {
                statusLabel.text = if (ok) {
                    getString(R.string.status_static_set, size)
                } else {
                    getString(R.string.status_static_failed, size)
                }
            }
        }
    }

    private fun applyLiveWallpaper() {
        WallStore.save(this, recipe, templateSlug)
        WallStore.notifyWallpaperChanged(this)
        statusLabel.text = if (!WallStore.audioEnabled(this)) {
            getString(R.string.status_live_audio_hint)
        } else {
            getString(R.string.status_live_started)
        }
        WallpaperSetup.openLivePicker(this)
    }

    private fun savePng() {
        statusLabel.text = getString(R.string.status_saving_png)
        val snapshot = recipe.copy()
        io.execute {
            val bitmap = WallpaperSetup.render(this, snapshot, 1.0f)
            val uri = bitmap?.let {
                WallpaperSetup.saveToGallery(this, it, "wallgen-${recipe.generator}-${recipe.seed}.png")
            }
            runOnUiThread {
                statusLabel.text = if (uri != null) {
                    getString(R.string.status_saved_gallery)
                } else {
                    getString(R.string.status_save_failed)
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
            box.addView(title, FrameLayout.LayoutParams(MATCH, WRAP, Gravity.BOTTOM))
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

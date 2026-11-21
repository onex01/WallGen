//! Описание «рецепта» генерации — единый контракт между CLI, GUI и Android.
//!
//! Рецепт полностью детерминирован: одинаковый рецепт + одинаковое железо даёт
//! один и тот же кадр при одинаковом `time`.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// Тип генерации (семейство стиля).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GeneratorKind {
    /// Глянцевые «ленты»/стеклянные слои (Monty, Blue Gradient).
    Ribbon,
    /// Мягкий mesh/aurora-градиент из цветных пятен.
    Mesh,
    /// Мрамор, чернила в воде, turbulence.
    Marble,
    /// Неоновые струящиеся линии на чёрном.
    Neon,
    /// Минимализм: планета, кольцо, мягкое свечение.
    Celestial,
    /// Геометрия, линии, паттерны.
    Geometry,
    /// Космические облака, туманность, дым.
    Nebula,
    /// Жидкость: капли, метаболы, желе.
    Liquid,
    /// Пучки волокон, струи, энергия.
    Strands,
    /// Топографические изолинии.
    Contour,
    /// Интерференция, круги на воде.
    Waves,
    /// Ирридесцентный голографик.
    Prism,
    /// Растровые точки, полутон.
    Halftone,
    /// Вихри, галактические спирали.
    Spiral,
}

impl GeneratorKind {
    pub const ALL: [GeneratorKind; 14] = [
        GeneratorKind::Ribbon,
        GeneratorKind::Mesh,
        GeneratorKind::Marble,
        GeneratorKind::Neon,
        GeneratorKind::Celestial,
        GeneratorKind::Geometry,
        GeneratorKind::Nebula,
        GeneratorKind::Liquid,
        GeneratorKind::Strands,
        GeneratorKind::Contour,
        GeneratorKind::Waves,
        GeneratorKind::Prism,
        GeneratorKind::Halftone,
        GeneratorKind::Spiral,
    ];

    pub fn name(self) -> &'static str {
        match self {
            GeneratorKind::Ribbon => "ribbon",
            GeneratorKind::Mesh => "mesh",
            GeneratorKind::Marble => "marble",
            GeneratorKind::Neon => "neon",
            GeneratorKind::Celestial => "celestial",
            GeneratorKind::Geometry => "geometry",
            GeneratorKind::Nebula => "nebula",
            GeneratorKind::Liquid => "liquid",
            GeneratorKind::Strands => "strands",
            GeneratorKind::Contour => "contour",
            GeneratorKind::Waves => "waves",
            GeneratorKind::Prism => "prism",
            GeneratorKind::Halftone => "halftone",
            GeneratorKind::Spiral => "spiral",
        }
    }

    pub fn shader_entry(self) -> &'static str {
        match self {
            GeneratorKind::Ribbon => "fs_ribbon",
            GeneratorKind::Mesh => "fs_mesh",
            GeneratorKind::Marble => "fs_marble",
            GeneratorKind::Neon => "fs_neon",
            GeneratorKind::Celestial => "fs_celestial",
            GeneratorKind::Geometry => "fs_geometry",
            GeneratorKind::Nebula => "fs_nebula",
            GeneratorKind::Liquid => "fs_liquid",
            GeneratorKind::Strands => "fs_strands",
            GeneratorKind::Contour => "fs_contour",
            GeneratorKind::Waves => "fs_waves",
            GeneratorKind::Prism => "fs_prism",
            GeneratorKind::Halftone => "fs_halftone",
            GeneratorKind::Spiral => "fs_spiral",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            GeneratorKind::Ribbon => "Глянцевые ленты, стеклянные слои",
            GeneratorKind::Mesh => "Мягкий mesh-градиент, aurora",
            GeneratorKind::Marble => "Мрамор, чернила в воде",
            GeneratorKind::Neon => "Неоновые линии на чёрном",
            GeneratorKind::Celestial => "Планета, кольцо, минимализм",
            GeneratorKind::Geometry => "Геометрия и паттерны",
            GeneratorKind::Nebula => "Космос, туманность, дым",
            GeneratorKind::Liquid => "Капли, метаболы, желе",
            GeneratorKind::Strands => "Волокна, струи, энергия",
            GeneratorKind::Contour => "Топографические линии",
            GeneratorKind::Waves => "Интерференция, круги на воде",
            GeneratorKind::Prism => "Голографик, ирридесценция",
            GeneratorKind::Halftone => "Растровые точки, полутон",
            GeneratorKind::Spiral => "Вихри, галактики",
        }
    }

    /// Имена вариантов — одно семейство, разный характер.
    pub fn variants(self) -> &'static [&'static str] {
        match self {
            GeneratorKind::Ribbon => &["silk", "glass", "wave", "fold"],
            GeneratorKind::Mesh => &["aurora", "bloom", "smoke", "dawn"],
            GeneratorKind::Marble => &["ink", "marble", "oil", "nebula"],
            GeneratorKind::Neon => &["contour", "tubes", "grid", "pulse"],
            GeneratorKind::Celestial => &["planet", "ring", "eclipse", "moon"],
            GeneratorKind::Geometry => &["grid", "orbits", "sacred", "circuit"],
            GeneratorKind::Nebula => &["cosmic", "smoke", "dust", "storm"],
            GeneratorKind::Liquid => &["blobs", "gel", "drops", "metal"],
            GeneratorKind::Strands => &["fibers", "veins", "energy", "silk"],
            GeneratorKind::Contour => &["topo", "terrain", "lines", "glow"],
            GeneratorKind::Waves => &["ripples", "interference", "plasma", "sea"],
            GeneratorKind::Prism => &["holo", "spectrum", "chrome", "film"],
            GeneratorKind::Halftone => &["dots", "lines", "cross", "hex"],
            GeneratorKind::Spiral => &["galaxy", "vortex", "shell", "whirl"],
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|k| k.name() == s)
    }

    pub fn category(self) -> &'static str {
        match self {
            GeneratorKind::Ribbon | GeneratorKind::Mesh => "flow",
            GeneratorKind::Marble | GeneratorKind::Liquid | GeneratorKind::Nebula => "ink",
            GeneratorKind::Neon | GeneratorKind::Prism | GeneratorKind::Halftone => "neon",
            GeneratorKind::Celestial
            | GeneratorKind::Waves
            | GeneratorKind::Spiral
            | GeneratorKind::Strands => "space",
            GeneratorKind::Geometry | GeneratorKind::Contour => "pattern",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GeneratorSpec {
    pub kind: GeneratorKind,
    /// Индекс варианта внутри семейства.
    pub variant: u32,
    pub seed: u32,
    /// Общий масштаб фигуры (больше — мельче детали).
    pub scale: f32,
    /// Сила искажения пространства.
    pub warp: f32,
    /// Детализация/октавы шума.
    pub detail: f32,
    /// Контраст палитры.
    pub contrast: f32,
    /// Количество слоёв/полос.
    pub bands: f32,
    /// Сила глянцевого блика.
    pub gloss: f32,
}

impl Default for GeneratorSpec {
    fn default() -> Self {
        Self {
            kind: GeneratorKind::Ribbon,
            variant: 0,
            seed: 42,
            scale: 1.0,
            warp: 0.55,
            detail: 5.0,
            contrast: 1.0,
            bands: 7.0,
            gloss: 0.5,
        }
    }
}

/// Палитра: имя встроенной палитры или явный список hex-цветов.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PaletteSpec {
    Name(String),
    Stops(Vec<String>),
}

impl Default for PaletteSpec {
    fn default() -> Self {
        PaletteSpec::Name("monty".into())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Colors {
    pub palette: PaletteSpec,
    /// Читать палитру задом наперёд.
    pub reverse: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Noise {
    /// Сила монохромного зерна, 0..1.
    pub amount: f32,
    /// Размер зерна в пикселях (1 — мелкое).
    pub size: f32,
}

impl Default for Noise {
    fn default() -> Self {
        Self {
            amount: 0.03,
            size: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Blur {
    /// Радиус размытия в пикселях (в координатах выходного изображения).
    pub radius: f32,
    /// Количество проходов (2+ даёт более гауссов профиль).
    pub iterations: u32,
}

impl Default for Blur {
    fn default() -> Self {
        Self {
            radius: 0.0,
            iterations: 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Post {
    pub vignette: f32,
    pub chromatic: f32,
    pub bloom: f32,
    pub brightness: f32,
    pub saturation: f32,
    /// Сдвиг оттенка, в оборотах (0..1).
    pub hue_shift: f32,
    /// Дизеринг против бандинга.
    pub dither: bool,
}

impl Default for Post {
    fn default() -> Self {
        Self {
            vignette: 0.3,
            chromatic: 0.0,
            bloom: 0.0,
            brightness: 1.0,
            saturation: 1.0,
            hue_shift: 0.0,
            dither: true,
        }
    }
}

/// Анимация: всё, что движется.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Animation {
    pub enabled: bool,
    /// Множитель времени: 0 — статика, 1 — обычная скорость.
    pub speed: f32,
    /// Базовое время последнего кадра (для статичной генерации).
    pub time: f32,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            enabled: false,
            speed: 1.0,
            time: 0.0,
        }
    }
}

/// Источник звука.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioSourceKind {
    /// Системный вывод (loopback): любой плеер.
    System,
    /// Микрофон — по умолчанию выключен.
    Mic,
    /// Файл (для тестов и видео-экспорта).
    File,
    /// Реакция выключена.
    Off,
}

impl AudioSourceKind {
    pub fn name(self) -> &'static str {
        match self {
            AudioSourceKind::System => "system",
            AudioSourceKind::Mic => "mic",
            AudioSourceKind::File => "file",
            AudioSourceKind::Off => "off",
        }
    }
}

/// Реакция на музыку.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Audio {
    pub enabled: bool,
    pub source: AudioSourceKind,
    /// Путь к WAV для `source = "file"`.
    pub file: String,
    pub gain: f32,
    /// Сглаживание нарастания, 0..1 (меньше — резче).
    pub attack: f32,
    /// Сглаживание спада, 0..1.
    pub release: f32,
    /// Насколько бас ускоряет движение.
    pub bass_speed: f32,
    /// Яркость вспышки на бит.
    pub beat_flash: f32,
    /// Насколько высокие добавляют ряби/деталей.
    pub treble_detail: f32,
    /// Автоматическая громкость: тихий трек реагирует так же, как громкий.
    pub auto_gain: bool,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            enabled: false,
            source: AudioSourceKind::System,
            file: String::new(),
            gain: 1.0,
            attack: 0.35,
            release: 0.12,
            bass_speed: 0.35,
            beat_flash: 0.55,
            treble_detail: 0.30,
            auto_gain: true,
        }
    }
}

/// Правило энергосбережения.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerCondition {
    /// Другое приложение развёрнуто на весь экран.
    FullscreenApp,
    /// Ноутбук/телефон на батарее.
    OnBattery,
    /// Экран выключен (DPMS / display off).
    ScreenOff,
    /// Сессия заблокирована.
    Locked,
    /// Окно обоев не видно.
    Hidden,
    /// Нет ввода N секунд.
    Idle,
    /// Нет звука N секунд.
    Silence,
    /// Окно перекрыто другим окном.
    Occluded,
}

/// Что делать при срабатывании условия.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    Pause,
    Throttle,
    /// Явная частота кадров.
    SetFps(u32),
    /// Рендер в половине разрешения с апскейлом.
    ReduceResolution,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PowerRule {
    pub when: PowerCondition,
    /// Через сколько секунд состояние считается наступившим (для Idle/Silence).
    pub secs: f32,
    pub action: PowerAction,
}

impl Default for PowerRule {
    fn default() -> Self {
        Self {
            when: PowerCondition::FullscreenApp,
            secs: 0.0,
            action: PowerAction::Pause,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Power {
    /// Кадров в секунду в активном режиме.
    pub fps_active: u32,
    /// Кадров в секунду в режиме энергосбережения.
    pub fps_powersave: u32,
    /// Нижняя граница диапазона (для адаптивного режима).
    pub fps_min: u32,
    /// Верхняя граница: можно расширять до 240.
    pub fps_max: u32,
    /// Снижать разрешение при просадке.
    pub adaptive_resolution: bool,
    /// Масштаб внутреннего рендера: 0.4–1.0.
    ///
    /// 1.0 — полное разрешение экрана, 0.5 — вдвое меньше с апскейлом.
    /// Сильно снижает нагрузку на GPU и расход батареи на телефонах.
    pub resolution_scale: f32,
    /// Правила, применяются по порядку; первое сработавшее определяет режим.
    pub rules: Vec<PowerRule>,
}

impl Default for Power {
    fn default() -> Self {
        Self {
            fps_active: 60,
            fps_powersave: 30,
            fps_min: 10,
            fps_max: 120,
            adaptive_resolution: true,
            resolution_scale: 1.0,
            rules: vec![
                PowerRule {
                    when: PowerCondition::ScreenOff,
                    secs: 0.0,
                    action: PowerAction::Pause,
                },
                PowerRule {
                    when: PowerCondition::Locked,
                    secs: 0.0,
                    action: PowerAction::Pause,
                },
                PowerRule {
                    when: PowerCondition::Hidden,
                    secs: 0.0,
                    action: PowerAction::Pause,
                },
                PowerRule {
                    when: PowerCondition::FullscreenApp,
                    secs: 0.0,
                    action: PowerAction::Pause,
                },
                PowerRule {
                    when: PowerCondition::OnBattery,
                    secs: 0.0,
                    action: PowerAction::Throttle,
                },
                PowerRule {
                    when: PowerCondition::Silence,
                    secs: 20.0,
                    action: PowerAction::Throttle,
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Output {
    pub width: u32,
    pub height: u32,
    pub format: String,
}

impl Output {
    pub fn dims(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

impl Default for Output {
    fn default() -> Self {
        Self {
            width: 2560,
            height: 1440,
            format: "png".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Recipe {
    pub generator: GeneratorSpec,
    pub colors: Colors,
    pub noise: Noise,
    pub blur: Blur,
    pub post: Post,
    pub animation: Animation,
    pub audio: Audio,
    pub power: Power,
    pub output: Output,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            generator: GeneratorSpec::default(),
            colors: Colors::default(),
            noise: Noise::default(),
            blur: Blur::default(),
            post: Post::default(),
            animation: Animation::default(),
            audio: Audio::default(),
            power: Power::default(),
            output: Output {
                width: 2560,
                height: 1440,
                format: "png".into(),
            },
        }
    }
}

impl Recipe {
    /// Разобрать рецепт. Секция `[template]` (метаданные шаблона) игнорируется,
    /// поэтому один и тот же файл годится и как шаблон, и как рецепт.
    pub fn from_toml(src: &str) -> Result<Self> {
        let mut value: toml::Value =
            toml::from_str(src).context("не удалось разобрать рецепт")?;
        if let Some(table) = value.as_table_mut() {
            table.remove("template");
        }
        value.try_into().context("не удалось разобрать рецепт")
    }

    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(self).context("не удалось сериализовать рецепт")
    }

    /// Применить `key=value` по «точечному» пути (`generator.seed=7`).
    pub fn set(&mut self, assignment: &str) -> Result<()> {
        let (path, raw) = assignment
            .split_once('=')
            .with_context(|| format!("ожидался формат ключ=значение: {assignment}"))?;
        let path = path.trim();
        let raw = raw.trim();
        if path.is_empty() {
            bail!("пустой ключ в {assignment}");
        }

        let mut value: toml::Value = toml::Value::try_from(self.clone())
            .context("не удалось превратить рецепт в значение")?;
        let parsed = parse_scalar(raw);

        let mut cursor = &mut value;
        let parts: Vec<&str> = path.split('.').collect();
        for (i, part) in parts.iter().enumerate() {
            if i + 1 == parts.len() {
                let table = cursor
                    .as_table_mut()
                    .with_context(|| format!("узел `{part}` не является таблицей"))?;
                table.insert((*part).to_string(), parsed.clone());
                break;
            }
            cursor = cursor
                .get_mut(*part)
                .with_context(|| format!("нет такого ключа: {}", parts[..=i].join(".")))?;
        }

        *self = value.try_into().context("значение не подходит рецепту")?;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        let (w, h) = (self.output.width, self.output.height);
        if !(16..=16384).contains(&w) || !(16..=16384).contains(&h) {
            bail!("недопустимый размер {w}x{h}: допустимо 16..16384 по каждой стороне");
        }
        if self.blur.radius < 0.0 {
            bail!("blur.radius не может быть отрицательным");
        }
        if self.noise.amount < 0.0 {
            bail!("noise.amount не может быть отрицательным");
        }
        if self.blur.iterations > 8 {
            bail!("blur.iterations: максимум 8");
        }
        if self.output.format != "png" {
            bail!("пока поддерживается только формат png");
        }
        let vcount = self.generator.kind.variants().len() as u32;
        if self.generator.variant >= vcount {
            bail!(
                "вариант {} не существует у генератора `{}` (доступно 0..{})",
                self.generator.variant,
                self.generator.kind.name(),
                vcount - 1
            );
        }
        if self.audio.enabled && self.audio.source == AudioSourceKind::File && self.audio.file.is_empty() {
            bail!("audio.source = \"file\", но не указан audio.file");
        }
        if self.power.fps_powersave == 0 || self.power.fps_active == 0 {
            bail!("частота кадров не может быть нулевой");
        }
        if !(0.25..=1.0).contains(&self.power.resolution_scale) {
            bail!(
                "power.resolution_scale должен быть в диапазоне 0.25..1.0, получено {}",
                self.power.resolution_scale
            );
        }
        for rule in &self.power.rules {
            if let PowerAction::SetFps(fps) = rule.action {
                if fps == 0 {
                    bail!("правило энергосбережения требует fps > 0");
                }
            }
        }
        Ok(())
    }
}

fn parse_scalar(raw: &str) -> toml::Value {
    if raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2 {
        return toml::Value::String(raw[1..raw.len() - 1].to_string());
    }
    if let Ok(v) = raw.parse::<i64>() {
        return toml::Value::Integer(v);
    }
    if let Ok(v) = raw.parse::<f32>() {
        return toml::Value::Float(v as f64);
    }
    if let Ok(v) = raw.parse::<bool>() {
        return toml::Value::Boolean(v);
    }
    toml::Value::String(raw.to_string())
}

/// Встроенные пресеты: (имя, TOML).
pub const PRESETS: &[(&str, &str)] = &[
    ("flow", include_str!("../../../presets/flow.toml")),
    ("aurora", include_str!("../../../presets/aurora.toml")),
    ("sunset", include_str!("../../../presets/sunset.toml")),
    ("marble", include_str!("../../../presets/marble.toml")),
    ("neon", include_str!("../../../presets/neon.toml")),
    ("celestial", include_str!("../../../presets/celestial.toml")),
    ("geometry", include_str!("../../../presets/geometry.toml")),
];

pub fn preset(name: &str) -> Result<Recipe> {
    let (_, src) = PRESETS
        .iter()
        .find(|(n, _)| *n == name)
        .with_context(|| {
            let names: Vec<_> = PRESETS.iter().map(|(n, _)| *n).collect();
            format!("нет пресета `{name}`; доступны: {}", names.join(", "))
        })?;
    Recipe::from_toml(src)
}

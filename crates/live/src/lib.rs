//! Живые обои на рабочий стол: Linux (X11, Wayland) и Windows.
//!
//! Крейт — библиотека: единый бинарник `wallgen` вызывает [`run`] для
//! подкоманды `wallgen live`, а [`manage`] отвечает за фоновый запуск,
//! PID-файл и автозапуск.

pub mod manage;
pub mod power;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use wallgen_audio::{CaptureTarget, LiveCapture};
use wallgen_core::render::{AudioState, Renderer};
use wallgen_core::{export, Gpu, Recipe};

#[cfg(target_os = "linux")]
mod host_linux;
#[cfg(target_os = "linux")]
mod host_wayland;
#[cfg(windows)]
mod host_windows;

/// Настройки запуска хоста.
#[derive(Debug, Clone, Default)]
pub struct LiveConfig {
    pub recipe: Recipe,
    /// Путь к рецепту: нужен для горячей перезагрузки при изменении файла.
    pub recipe_path: Option<PathBuf>,
    /// Отладочный режим: сохранить один кадр в файл и выйти.
    pub output: Option<PathBuf>,
    pub fps_override: Option<u32>,
    /// Не печатать приветствие (фоновый запуск).
    pub quiet: bool,
}

/// Запустить живые обои. Блокирует поток до выхода.
pub fn run(config: LiveConfig) -> Result<()> {
    install_panic_hook();

    if !config.quiet {
        println!(
            "wallgen live: {} [{}], {}x{}",
            config.recipe.generator.kind.name(),
            config.recipe.generator.variant,
            config.recipe.output.width,
            config.recipe.output.height
        );
    }

    #[cfg(windows)]
    {
        host_windows::run(config)
    }

    #[cfg(target_os = "linux")]
    {
        // Wayland предпочтительнее: если есть layer-shell, окно ляжет
        // именно на слой обоев, а не «под все окна».
        if host_wayland::available() {
            return host_wayland::run(config);
        }
        host_linux::run(config)
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = config;
        anyhow::bail!("живые обои поддержаны на Linux и Windows")
    }
}

/// Прочитать рецепт по пути или взять шаблон по умолчанию.
pub fn load_recipe(path: Option<PathBuf>) -> Result<Recipe> {
    load_recipe_quiet(path, false)
}

/// То же, но без сообщений (фоновый запуск).
pub fn load_recipe_quiet(path: Option<PathBuf>, quiet: bool) -> Result<Recipe> {
    let path = path.or_else(default_recipe_path);

    match path {
        Some(p) if p.exists() => {
            let src = std::fs::read_to_string(&p)
                .with_context(|| format!("не удалось прочитать {}", p.display()))?;
            let mut recipe = Recipe::from_toml(&src)?;
            fill_screen(&mut recipe);
            Ok(recipe)
        }
        _ => {
            if !quiet {
                println!("рецепт не найден — использую шаблон по умолчанию");
            }
            let mut recipe = wallgen_core::template::get("ribbon-silk")
                .map(|t| t.recipe)
                .unwrap_or_default();
            fill_screen(&mut recipe);
            Ok(recipe)
        }
    }
}

/// Рецепт по умолчанию — сохранённый приложением `live.toml`.
pub fn default_recipe_path() -> Option<PathBuf> {
    Some(manage::config_dir().join("live.toml"))
}

/// Подогнать рецепт под разрешение основного монитора.
fn fill_screen(recipe: &mut Recipe) {
    if let Some((w, h)) = power::primary_screen_size() {
        recipe.output.width = w;
        recipe.output.height = h;
    }
    recipe.animation.enabled = true;
    if recipe.animation.speed <= 0.0 {
        recipe.animation.speed = 1.0;
    }
}

/// Общий рантайм для хостов: рендер в поверхность окна + звук + правила питания.
pub struct LiveRuntime {
    pub renderer: Option<Renderer>,
    pub recipe: Recipe,
    pub surface: Option<wgpu::Surface<'static>>,
    pub config: Option<wgpu::SurfaceConfiguration>,
    pub audio: Option<LiveCapture>,
    pub audio_state: AudioState,
    pub time: f32,
    pub last_frame: Option<std::time::Instant>,
    /// Отдельная метка для продвижения времени анимации.
    pub last_tick: Option<std::time::Instant>,
    pub fps_override: Option<u32>,
    /// Рецепт на диске и время его последнего изменения.
    pub recipe_path: Option<PathBuf>,
    last_recipe_check: Option<std::time::Instant>,
    recipe_mtime: Option<std::time::SystemTime>,
}

impl LiveRuntime {
    pub fn new(recipe: Recipe, fps_override: Option<u32>) -> Result<Self> {
        Ok(Self {
            renderer: None,
            recipe,
            surface: None,
            config: None,
            audio: None,
            audio_state: AudioState::default(),
            time: 0.0,
            last_frame: None,
            last_tick: None,
            fps_override,
            recipe_path: None,
            last_recipe_check: None,
            recipe_mtime: None,
        })
    }

    /// Следить за файлом рецепта: настройки из GUI применяются на лету.
    pub fn watch_recipe(&mut self, path: Option<PathBuf>) {
        self.recipe_mtime = path.as_ref().and_then(|p| mtime(p));
        self.recipe_path = path;
    }

    /// Перечитать рецепт, если файл изменился. Возвращает true при перезагрузке.
    pub fn reload_if_changed(&mut self) -> bool {
        let Some(path) = self.recipe_path.clone() else {
            return false;
        };
        let now = std::time::Instant::now();
        if let Some(last) = self.last_recipe_check {
            if now.duration_since(last).as_secs() < 2 {
                return false;
            }
        }
        self.last_recipe_check = Some(now);

        let current = mtime(&path);
        if current.is_none() || current == self.recipe_mtime {
            return false;
        }
        self.recipe_mtime = current;

        let Ok(src) = std::fs::read_to_string(&path) else {
            return false;
        };
        let Ok(mut recipe) = Recipe::from_toml(&src) else {
            return false;
        };
        // размер берём у поверхности, а не из файла
        if let Some(cfg) = &self.config {
            recipe.output.width = cfg.width;
            recipe.output.height = cfg.height;
        }
        recipe.animation.enabled = true;
        if recipe.animation.speed <= 0.0 {
            recipe.animation.speed = 1.0;
        }
        self.recipe = recipe;
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.reset_adaptive();
        }
        self.restart_audio();
        println!("рецепт перезагружен: {}", path.display());
        true
    }

    pub fn start_audio(&mut self) {
        if !self.recipe.audio.enabled {
            return;
        }
        match LiveCapture::start(
            CaptureTarget::System,
            self.recipe.audio.attack,
            self.recipe.audio.release,
        ) {
            Ok(cap) => {
                println!("звук: {}", cap.device_name);
                self.audio = Some(cap);
            }
            Err(e) => eprintln!("звук недоступен: {e}"),
        }
    }

    /// Перезапустить захват — например, если в рецепте поменялись сглаживания.
    fn restart_audio(&mut self) {
        self.audio = None;
        self.audio_state = AudioState::default();
        self.start_audio();
    }

    pub fn poll_audio(&mut self) {
        if let Some(cap) = &self.audio {
            let s = cap.spectrum.get();
            self.audio_state = AudioState {
                bass: s.bass,
                mid: s.mid,
                treble: s.treble,
                level: s.level,
                beat: s.beat,
                beat_phase: s.beat_phase,
                silence: s.silence,
            };
        }
    }

    /// Ограничение FPS с учётом правил `[power]`.
    pub fn wants_frame(&mut self, state: &power::HostState) -> bool {
        let p = &self.recipe.power;
        let fps = if let Some(f) = self.fps_override {
            f
        } else {
            let mut fps = if state.powersave {
                p.fps_powersave
            } else {
                p.fps_active
            };
            for rule in &p.rules {
                if let wallgen_core::recipe::PowerAction::SetFps(v) = rule.action {
                    if rule_matches(rule, state, self.audio_state.silence) {
                        fps = fps.min(v);
                    }
                }
            }
            fps.clamp(p.fps_min.min(p.fps_max), p.fps_max).max(1)
        };

        if fps == 0 {
            return false;
        }
        let interval = 1.0 / fps as f64;
        let now = std::time::Instant::now();
        match self.last_frame {
            Some(t) if now.duration_since(t).as_secs_f64() < interval => false,
            _ => {
                self.last_frame = Some(now);
                true
            }
        }
    }

    /// Продвинуть время и нарисовать кадр.
    pub fn draw_surface(&mut self) -> Result<()> {
        let Some(surface) = &self.surface else {
            return Ok(());
        };
        let Some(config) = &self.config else {
            return Ok(());
        };
        let Some(renderer) = self.renderer.as_mut() else {
            return Ok(());
        };

        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => f,
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => return Ok(()),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut recipe = self.recipe.clone();
        recipe.output.width = config.width;
        recipe.output.height = config.height;

        // бюджет кадра из рецепта — включает адаптивное разрешение
        let fps = self.recipe.power.fps_active.max(1);
        renderer.set_frame_budget(1000.0 / fps as f32);

        let started = std::time::Instant::now();
        renderer.render_to_view(&recipe, &self.audio_state, self.time, &view, config.format)?;
        renderer.gpu.queue.present(frame);
        renderer.note_frame_time(started.elapsed().as_secs_f32() * 1000.0);
        Ok(())
    }

    /// Один кадр в файл — полезно для проверки без окна.
    pub fn save_frame(&mut self, path: &PathBuf) -> Result<()> {
        let gpu = Gpu::new_headless()?;
        let mut renderer = Renderer::new(gpu, self.recipe.output.width, self.recipe.output.height)?;
        let pixels = renderer.render_with_audio(&self.recipe, &self.audio_state, self.time)?;
        export::save_png(
            path,
            self.recipe.output.width,
            self.recipe.output.height,
            &pixels,
        )?;
        println!("кадр сохранён: {}", path.display());
        Ok(())
    }

    pub fn tick_time(&mut self) {
        let now = std::time::Instant::now();
        let dt = now
            .duration_since(self.last_tick.unwrap_or(now))
            .as_secs_f32()
            .min(0.1);
        self.last_tick = Some(now);
        self.time += dt * self.recipe.animation.speed.max(0.0);
    }
}

fn mtime(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn rule_matches(
    rule: &wallgen_core::recipe::PowerRule,
    state: &power::HostState,
    silence: f32,
) -> bool {
    use wallgen_core::recipe::{PowerAction, PowerCondition};
    if matches!(rule.action, PowerAction::Pause) && matches!(rule.when, PowerCondition::ScreenOff) {
        return state.screen_off;
    }
    if matches!(rule.action, PowerAction::Pause)
        && matches!(rule.when, PowerCondition::FullscreenApp)
    {
        return state.fullscreen;
    }
    if matches!(rule.action, PowerAction::Throttle) && matches!(rule.when, PowerCondition::OnBattery)
    {
        return state.on_battery;
    }
    if matches!(rule.action, PowerAction::Throttle) && matches!(rule.when, PowerCondition::Silence) {
        return silence > 0.5;
    }
    false
}

fn install_panic_hook() {
    let _ = std::panic::take_hook();
    std::panic::set_hook(Box::new(|info| {
        eprintln!("wallgen live: паника: {info}");
    }));
}

#[allow(dead_code)]
fn _unused(_: Arc<()>) {}

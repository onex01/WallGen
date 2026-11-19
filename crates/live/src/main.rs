//! `wallgen-live` — живые обои на рабочий стол (Linux и Windows).

mod power;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use wallgen_audio::{CaptureTarget, LiveCapture};
use wallgen_core::render::{AudioState, Renderer};
use wallgen_core::{export, Gpu, Recipe};

#[cfg(target_os = "linux")]
mod host_linux;
#[cfg(windows)]
mod host_windows;

fn main() -> Result<()> {
    env_logger_init();

    let args: Vec<String> = std::env::args().collect();
    let mut recipe_path: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut fps_override: Option<u32> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--recipe" | "-r" => {
                i += 1;
                recipe_path = args.get(i).map(PathBuf::from);
            }
            "--output" | "-o" => {
                i += 1;
                output = args.get(i).map(PathBuf::from);
            }
            "--fps" => {
                i += 1;
                fps_override = args.get(i).and_then(|v| v.parse().ok());
            }
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            "--version" | "-V" => {
                println!("wallgen-live {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            other => {
                eprintln!("неизвестный аргумент: {other}");
                print_help();
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let recipe = load_recipe(recipe_path)?;
    println!(
        "wallgen-live: {} [{}], {}x{}",
        recipe.generator.kind.name(),
        recipe.generator.variant,
        recipe.output.width,
        recipe.output.height
    );

    let config = LiveConfig {
        recipe,
        output,
        fps_override,
    };

    #[cfg(windows)]
    {
        host_windows::run(config)
    }

    #[cfg(target_os = "linux")]
    {
        host_linux::run(config)
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = config;
        anyhow::bail!("живые обои поддержаны на Linux и Windows")
    }
}

fn print_help() {
    println!(
        "wallgen-live — живые обои\n\n\
         Использование: wallgen-live [опции]\n\n\
         Опции:\n\
           -r, --recipe <файл>   TOML рецепт (по умолчанию — из настроек приложения)\n\
           -o, --output <файл>   куда писать PNG-снимок кадра и выйти (отладка)\n\
               --fps <число>     жёстко задать частоту кадров\n\
           -h, --help            эта справка"
    );
}

fn env_logger_init() {
    // простой вывод ошибок без внешних зависимостей
    let _ = std::panic::take_hook();
    std::panic::set_hook(Box::new(|info| {
        eprintln!("wallgen-live: паника: {info}");
    }));
}

/// Настройки запуска хоста.
pub struct LiveConfig {
    pub recipe: Recipe,
    pub output: Option<PathBuf>,
    pub fps_override: Option<u32>,
}

/// Рецепт по умолчанию — сохранённый приложением `live.toml`.
fn load_recipe(path: Option<PathBuf>) -> Result<Recipe> {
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
            println!("рецепт не найден — использую шаблон по умолчанию");
            let mut recipe = wallgen_core::template::get("ribbon-silk")
                .map(|t| t.recipe)
                .unwrap_or_default();
            fill_screen(&mut recipe);
            Ok(recipe)
        }
    }
}

fn default_recipe_path() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        return Some(PathBuf::from(dir).join("wallgen/live.toml"));
    }
    if let Ok(home) = std::env::var("HOME") {
        return Some(PathBuf::from(home).join(".config/wallgen/live.toml"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        return Some(PathBuf::from(appdata).join("wallgen/live.toml"));
    }
    None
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
        })
    }

    pub fn start_audio(&mut self) {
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

        renderer.render_to_view(&recipe, &self.audio_state, self.time, &view, config.format)?;
        renderer.gpu.queue.present(frame);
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

/// Раздача общей ошибки о неподдержке.
pub fn unsupported() -> anyhow::Error {
    anyhow::anyhow!("живые обои не поддержаны на этой платформе")
}

#[allow(dead_code)]
fn _unused(_: Arc<()>) {}

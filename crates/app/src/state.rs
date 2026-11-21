//! Общее состояние приложения между вкладками.

use wallgen_core::i18n::{tr, trf};
use std::path::PathBuf;

use eframe::egui;

use wallgen_core::recipe::{GeneratorKind, Recipe};
use wallgen_core::render::{AudioState, Renderer};
use wallgen_core::template::Template;
use wallgen_core::{Gpu, export};

/// Что делать с кадром: превью в окне или полный рендер.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Editor,
    Templates,
    Live,
    Power,
}

pub struct Preview {
    pub texture: Option<egui::TextureHandle>,
    pub width: u32,
    pub height: u32,
    pub last_ms: f64,
    pub dirty: bool,
}

pub struct App {
    pub renderer: Option<Renderer>,
    pub gpu_label: String,
    pub recipe: Recipe,
    pub preview: Preview,
    pub status: String,

    pub tab: Tab,
    pub templates: Vec<Template>,
    pub template_filter: Option<String>,

    pub output_dir: PathBuf,
    pub exported: Vec<PathBuf>,

    // анимация и звук
    pub animation_running: bool,
    pub anim_time: f32,
    pub last_frame: Option<std::time::Instant>,
    pub live_audio: Option<wallgen_audio::LiveCapture>,
    pub audio_state: AudioState,
    pub audio_error: Option<String>,

    pub preview_width: u32,
    pub lock_aspect: bool,
    pub aspect_ratio: f32,

    /// Последний отрендеренный кадр (для загрузки в текстуру egui).
    pub last_pixels: Option<(u32, u32, Vec<u8>)>,
    /// Время последнего рендера — для ограничения FPS.
    pub last_render: Option<std::time::Instant>,
    /// Язык интерфейса (переключается в верхней панели).
    pub lang: wallgen_core::i18n::Lang,
}

impl App {
    pub fn new() -> Self {
        let mut recipe = wallgen_core::recipe::preset("flow").unwrap_or_default();
        recipe.output.width = 2560;
        recipe.output.height = 1440;

        let (renderer, gpu_label) = match Gpu::new_headless() {
            Ok(gpu) => {
                let label = format!("{} [{:?}]", gpu.info.name, gpu.info.backend);
                match Renderer::new(gpu, 1024, 576) {
                    Ok(r) => (Some(r), label),
                    Err(e) => (None, trf("ошибка рендера: {e}", &[("e", e.to_string())])),
                }
            }
            Err(e) => (None, trf("нет GPU: {e}", &[("e", e.to_string())])),
        };

        let templates = wallgen_core::template::all();
        let aspect = recipe.output.width as f32 / recipe.output.height as f32;

        Self {
            renderer,
            gpu_label,
            recipe,
            preview: Preview {
                texture: None,
                width: 1024,
                height: 576,
                last_ms: 0.0,
                dirty: true,
            },
            status: tr("Готово").into(),
            tab: Tab::Editor,
            templates,
            template_filter: None,
            output_dir: PathBuf::from("wallpapers"),
            exported: Vec::new(),
            animation_running: false,
            anim_time: 0.0,
            last_frame: None,
            live_audio: None,
            audio_state: AudioState::default(),
            audio_error: None,
            preview_width: 1024,
            lock_aspect: true,
            aspect_ratio: aspect,
            last_pixels: None,
            last_render: None,
            lang: wallgen_core::i18n::current(),
        }
    }

    pub fn preview_size(&self) -> (u32, u32) {
        let aspect = self.aspect_ratio.max(0.1);
        let w = self.preview_width;
        let h = ((w as f32 / aspect).round() as u32).max(16);
        (w, h)
    }

    /// Отрисовать один кадр превью.
    pub fn render_preview(&mut self) {
        let (w, h) = self.preview_size();
        let Some(renderer) = self.renderer.as_mut() else {
            self.status = tr("Рендер недоступен: нет GPU").into();
            return;
        };

        let mut preview = self.recipe.clone();
        preview.output.width = w;
        preview.output.height = h;

        let started = std::time::Instant::now();
        match renderer.render_with_audio(&preview, &self.audio_state, self.anim_time) {
            Ok(pixels) => {
                self.preview.width = w;
                self.preview.height = h;
                self.preview.last_ms = started.elapsed().as_secs_f64() * 1000.0;
                self.preview.dirty = false;
                self.last_pixels = Some((w, h, pixels));
                self.status = trf(
                    "Превью {w}x{h} за {:.0} мс",
                    &[
                        ("w", w.to_string()),
                        ("h", h.to_string()),
                        ("", format!("{:.0}", self.preview.last_ms)),
                    ],
                );
            }
            Err(e) => self.status = trf("Ошибка рендера: {e}", &[("e", e.to_string())]),
        }
    }

    pub fn export_full(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            self.status = tr("Экспорт недоступен: нет GPU").into();
            return;
        };
        let started = std::time::Instant::now();
        let (w, h) = (self.recipe.output.width, self.recipe.output.height);

        // полный кадр — всегда в момент anim_time, чтобы соответствовать превью
        let t = self.anim_time;
        match renderer.render_with_audio(&self.recipe, &self.audio_state, t) {
            Ok(pixels) => {
                let name = format!(
                    "{}-{}-{:08x}-{w}x{h}.png",
                    self.recipe.generator.kind.name(),
                    self.recipe.generator.variant,
                    self.recipe.generator.seed
                );
                let path = self.output_dir.join(name);
                match export::save_png(&path, w, h, &pixels) {
                    Ok(()) => {
                        self.status = trf(
                            "Сохранено {w}x{h} за {:.1} с: {}",
                            &[
                                ("w", w.to_string()),
                                ("h", h.to_string()),
                                ("", format!("{:.1}", started.elapsed().as_secs_f32())),
                                ("", path.display().to_string()),
                            ],
                        );
                        self.exported.push(path);
                    }
                    Err(e) => self.status = trf("Ошибка записи: {e}", &[("e", e.to_string())]),
                }
            }
            Err(e) => self.status = trf("Ошибка экспорта: {e}", &[("e", e.to_string())]),
        }
    }

    pub fn apply_template(&mut self, slug: &str) {
        if let Ok(t) = wallgen_core::template::get(slug) {
            let (w, h) = (self.recipe.output.width, self.recipe.output.height);
            let mut r = t.recipe;
            r.output.width = w;
            r.output.height = h;
            self.recipe = r;
            self.aspect_ratio = w as f32 / h as f32;
            self.preview.dirty = true;
            self.status = trf("Шаблон: {}", &[("", t.name)]);
        }
    }

    pub fn set_generator(&mut self, kind: GeneratorKind) {
        self.recipe.generator.kind = kind;
        self.recipe.generator.variant = 0;
        self.preview.dirty = true;
    }

    pub fn randomize_seed(&mut self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u32)
            .unwrap_or(1);
        let mut x = now;
        x ^= x >> 16;
        x = x.wrapping_mul(0x21f0_aaad);
        x ^= x >> 15;
        self.recipe.generator.seed = x;
        self.preview.dirty = true;
    }

    pub fn toggle_audio_capture(&mut self) {
        if self.live_audio.is_some() {
            self.live_audio = None;
            self.audio_state = AudioState::default();
            self.audio_error = None;
            self.status = tr("Захват звука остановлен").into();
            return;
        }

        match wallgen_audio::LiveCapture::start(
            wallgen_audio::CaptureTarget::System,
            self.recipe.audio.attack,
            self.recipe.audio.release,
        ) {
            Ok(cap) => {
                self.status = trf("Слушаю: {}", &[("", cap.device_name.clone())]);
                self.audio_error = None;
                self.live_audio = Some(cap);
                self.recipe.audio.enabled = true;
                self.recipe.audio.source = wallgen_core::recipe::AudioSourceKind::System;
            }
            Err(e) => {
                self.audio_error = Some(e.to_string());
                self.status = trf("Не удалось включить звук: {e}", &[("e", e.to_string())]);
            }
        }
    }

    /// Подтянуть свежий спектр из аудио-потока.
    pub fn poll_audio(&mut self) {
        if let Some(cap) = &self.live_audio {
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

    /// Ожидаемый FPS с учётом правил энергосбережения.
    pub fn target_fps(&self) -> u32 {
        let p = &self.recipe.power;
        let mut fps = if self.anim_is_throttled() {
            p.fps_powersave
        } else {
            p.fps_active
        };
        fps = fps.clamp(p.fps_min.min(p.fps_max), p.fps_max);

        // правило SetFps
        for rule in &p.rules {
            if let wallgen_core::recipe::PowerAction::SetFps(v) = rule.action {
                if self.rule_active(rule) {
                    fps = fps.min(v);
                }
            }
        }
        if p.rules.iter().any(|r| {
            matches!(r.action, wallgen_core::recipe::PowerAction::Pause) && self.rule_active(r)
        }) {
            return 0;
        }
        fps
    }

    fn rule_active(&self, rule: &wallgen_core::recipe::PowerRule) -> bool {
        use wallgen_core::recipe::PowerCondition::*;
        match rule.when {
            Silence => self.audio_state.silence > 0.5,
            // в редакторе эти условия не применимы — считаем выключенными
            FullscreenApp | ScreenOff | Locked | Hidden | Occluded | Idle | OnBattery => false,
        }
    }

    fn anim_is_throttled(&self) -> bool {
        self.recipe
            .power
            .rules
            .iter()
            .any(|r| {
                matches!(r.action, wallgen_core::recipe::PowerAction::Throttle)
                    && self.rule_active(r)
            })
    }
}

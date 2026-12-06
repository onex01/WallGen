//! Рендер-граф: генератор -> blur -> [bloom] -> финальный проход -> readback.

use std::collections::HashMap;

use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};

use crate::gpu::Gpu;
use crate::palette;
use crate::recipe::{GeneratorKind, Recipe};

const COMMON: &str = include_str!("shaders/common.wgsl");
const BLUR: &str = include_str!("shaders/blur.wgsl");
const FINAL: &str = include_str!("shaders/final.wgsl");

const GEN_RIBBON: &str = include_str!("shaders/gen/ribbon.wgsl");
const GEN_MESH: &str = include_str!("shaders/gen/mesh.wgsl");
const GEN_MARBLE: &str = include_str!("shaders/gen/marble.wgsl");
const GEN_NEON: &str = include_str!("shaders/gen/neon.wgsl");
const GEN_CELESTIAL: &str = include_str!("shaders/gen/celestial.wgsl");
const GEN_GEOMETRY: &str = include_str!("shaders/gen/geometry.wgsl");
const GEN_NEBULA: &str = include_str!("shaders/gen/nebula.wgsl");
const GEN_LIQUID: &str = include_str!("shaders/gen/liquid.wgsl");
const GEN_STRANDS: &str = include_str!("shaders/gen/strands.wgsl");
const GEN_CONTOUR: &str = include_str!("shaders/gen/contour.wgsl");
const GEN_WAVES: &str = include_str!("shaders/gen/waves.wgsl");
const GEN_PRISM: &str = include_str!("shaders/gen/prism.wgsl");
const GEN_HALFTONE: &str = include_str!("shaders/gen/halftone.wgsl");
const GEN_SPIRAL: &str = include_str!("shaders/gen/spiral.wgsl");

const WORK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const OUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Текущее состояние звука, обновляется из аудио-потока.
#[derive(Copy, Clone, Debug, Default)]
pub struct AudioState {
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub level: f32,
    pub beat: f32,
    pub beat_phase: f32,
    pub silence: f32,
}

/// Униформ-блок; раскладка совпадает с `struct Params` в common.wgsl.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Params {
    pub resolution: [f32; 2],
    pub time: f32,
    pub seed: u32,

    pub scale: f32,
    pub warp: f32,
    pub detail: f32,
    pub contrast: f32,

    pub noise_amount: f32,
    pub blur_radius: f32,
    pub vignette: f32,
    pub chromatic: f32,

    pub bloom: f32,
    pub brightness: f32,
    pub saturation: f32,
    pub hue_shift: f32,

    pub blur_dir: [f32; 2],
    pub bands: f32,
    pub gloss: f32,

    pub noise_size: f32,
    pub dither: f32,
    pub bloom_radius: f32,
    pub bloom_strength: f32,

    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub level: f32,

    pub beat: f32,
    pub beat_phase: f32,
    pub silence: f32,
    pub anim_speed: f32,

    pub variant: f32,
    pub react_bass: f32,
    pub react_beat: f32,
    pub react_treble: f32,

    /// 1.0 — кодируем sRGB в шейдере (цель не-sRGB), 0.0 — цель уже sRGB.
    pub encode_srgb: f32,
    /// Размер входной текстуры финального прохода.
    pub src_w: f32,
    pub src_h: f32,
    pub pad_srgb2: f32,
}

const _: () = assert!(std::mem::size_of::<Params>() == 160);

#[cfg(test)]
fn seed_offset(seed: u32) -> f32 {
    let mut x = seed;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x >> 8) as f32 / 16_777_216.0
}

#[cfg(test)]
mod seed_tests {
    use super::{seed_offset, Renderer};
    use crate::recipe::{GeneratorKind, Recipe};

    #[test]
    fn large_seeds_produce_stable_distinct_offsets() {
        let seeds = [0, 1, 16_777_216, 16_777_217, u32::MAX - 1, u32::MAX];
        let offsets: Vec<_> = seeds.into_iter().map(seed_offset).collect();

        assert_eq!(offsets, seeds.map(seed_offset));
        assert!(offsets.iter().all(|v| (0.0..1.0).contains(v)));
        for pair in offsets.windows(2) {
            assert_ne!(pair[0], pair[1], "seeds must not collapse to one offset");
        }
    }

    #[test]
    fn png_render_is_deterministic_and_seed_sensitive_at_multiple_sizes() {
        let Ok(gpu) = crate::Gpu::new_headless() else {
            eprintln!("skipping GPU render regression: no headless GPU");
            return;
        };
        let mut renderer = Renderer::new(gpu, 160, 90).unwrap();
        let mut recipe = Recipe::default();
        recipe.generator.kind = GeneratorKind::Waves;
        recipe.generator.variant = 0;
        recipe.generator.seed = 16_777_216;
        recipe.noise.amount = 0.0;
        recipe.output.width = 160;
        recipe.output.height = 90;

        let first = renderer.render(&recipe).unwrap();
        let repeat = renderer.render(&recipe).unwrap();
        assert_eq!(first, repeat, "same seed must render byte-for-byte identically");

        recipe.generator.seed = 16_777_217;
        let adjacent = renderer.render(&recipe).unwrap();
        assert_ne!(first, adjacent, "adjacent large seeds must differ");

        recipe.generator.seed = u32::MAX;
        let max_seed = renderer.render(&recipe).unwrap();
        assert_ne!(first, max_seed, "u32::MAX must not collapse to another seed");

        recipe.output.width = 320;
        recipe.output.height = 180;
        recipe.generator.seed = 16_777_216;
        let large = renderer.render(&recipe).unwrap();
        recipe.generator.seed = 16_777_217;
        let large_adjacent = renderer.render(&recipe).unwrap();
        assert_ne!(large, large_adjacent, "seed distinction must hold at 320x180");
    }
}

impl Params {
    fn from_recipe(r: &Recipe, audio: &AudioState, time: f32) -> Self {
        let audio_on = r.audio.enabled;
        Self {
            resolution: [r.output.width as f32, r.output.height as f32],
            time,
            seed: r.generator.seed,
            scale: r.generator.scale,
            warp: r.generator.warp,
            detail: r.generator.detail,
            contrast: r.generator.contrast,
            noise_amount: r.noise.amount,
            blur_radius: r.blur.radius,
            vignette: r.post.vignette,
            chromatic: r.post.chromatic,
            bloom: r.post.bloom,
            brightness: r.post.brightness,
            saturation: r.post.saturation,
            hue_shift: r.post.hue_shift,
            blur_dir: [0.0, 0.0],
            bands: r.generator.bands,
            gloss: r.generator.gloss,
            noise_size: r.noise.size,
            dither: if r.post.dither { 1.0 } else { 0.0 },
            bloom_radius: 0.0,
            bloom_strength: r.post.bloom,
            bass: if audio_on { audio.bass } else { 0.0 },
            mid: if audio_on { audio.mid } else { 0.0 },
            treble: if audio_on { audio.treble } else { 0.0 },
            level: if audio_on { audio.level } else { 0.0 },
            beat: if audio_on { audio.beat } else { 0.0 },
            beat_phase: if audio_on { audio.beat_phase } else { 1.0 },
            silence: if audio_on { audio.silence } else { 1.0 },
            anim_speed: if r.animation.enabled {
                r.animation.speed.max(0.0)
            } else {
                0.0
            },
            variant: r.generator.variant as f32,
            react_bass: r.audio.bass_speed,
            react_beat: r.audio.beat_flash,
            react_treble: r.audio.treble_detail,
            encode_srgb: 1.0,
            src_w: r.output.width as f32,
            src_h: r.output.height as f32,
            pad_srgb2: 0.0,
        }
    }

    /// Время, которое реально увидит шейдер.
    fn effective_time(recipe: &Recipe, t: f32) -> f32 {
        if recipe.animation.enabled {
            recipe.animation.time + t * recipe.animation.speed
        } else {
            recipe.animation.time
        }
    }
}

/// Параметры создания рендерера.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    /// Экономить память: рабочие текстуры в `Rgba8Unorm` вместо `Rgba16Float`.
    ///
    /// Вдвое меньше видеопамяти, чуть менее точное размытие. Для телефонов
    /// с 2–3 ГБ ОЗУ это заметная разница.
    pub low_memory: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self { low_memory: false }
    }
}

pub struct Renderer {
    pub gpu: Gpu,
    width: u32,
    height: u32,
    /// Формат рабочих текстур (зависит от `low_memory`).
    work_format: wgpu::TextureFormat,

    params_main: wgpu::Buffer,
    params_blur_h: wgpu::Buffer,
    params_blur_v: wgpu::Buffer,
    params_bloom_h: wgpu::Buffer,
    params_bloom_v: wgpu::Buffer,
    /// Параметры финального прохода: разрешение цели может отличаться от
    /// разрешения сцены (`power.resolution_scale`), поэтому буфер отдельный.
    params_final: wgpu::Buffer,

    palette_tex: wgpu::Texture,
    palette_view: wgpu::TextureView,
    dummy_view: wgpu::TextureView,
    sampler: wgpu::Sampler,

    tex_a: wgpu::Texture,
    view_a: wgpu::TextureView,
    tex_b: wgpu::Texture,
    view_b: wgpu::TextureView,
    glow_tex: wgpu::Texture,
    glow_view: wgpu::TextureView,
    out_tex: wgpu::Texture,
    out_view: wgpu::TextureView,

    /// Буфер для чтения кадра на CPU. Создаётся только когда нужен:
    /// живым обоям readback не требуется, а это десятки мегабайт.
    readback: Option<wgpu::Buffer>,
    padded_row: u32,

    bgl: wgpu::BindGroupLayout,
    /// Модуль с общими функциями, blur и final — не зависит от генератора.
    ///
    /// Хранится, чтобы шейдерный кэш драйвера переиспользовал общий код
    /// при компиляции генераторов.
    #[allow(dead_code)]
    common_module: wgpu::ShaderModule,
    /// Пайплайн активного генератора: создаётся лениво.
    ///
    /// На телефонах компиляция всех 14 генераторов занимает ~10 секунд,
    /// поэтому собираем только тот, который реально рисуется.
    generator_pipeline: Option<(GeneratorKind, wgpu::RenderPipeline)>,
    blur_pipeline: wgpu::RenderPipeline,
    final_pipeline: wgpu::RenderPipeline,
    /// Финальный проход под конкретный формат поверхности (Android/окно).
    surface_final_pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    layout: wgpu::PipelineLayout,

    /// Кэш bind groups: они зависят только от буферов и текстур, которые
    /// живут до следующей смены размера. Создавать их каждый кадр — заметная
    /// нагрузка на мобильные драйверы.
    bind_groups: Option<BindGroups>,
    /// Ключ загруженной палитры: не переписываем LUT без изменений.
    palette_key: Option<String>,

    /// Адаптивное разрешение: масштаб подстраивается под реальное время кадра.
    adaptive: AdaptiveScale,
    /// Масштаб, с которым отрисован последний кадр (для диагностики).
    last_scale: f32,
}

/// Автоматический подбор масштаба рендера под мощность GPU.
///
/// Идея: если кадр стабильно не укладывается в бюджет, разрешение снижается
/// (до [`AdaptiveScale::MIN_SCALE`]); когда запас есть — возвращается к
/// заданному в рецепте. Так слабые устройства не греются и не дёргаются.
#[derive(Debug, Clone)]
pub struct AdaptiveScale {
    /// Текущий рабочий масштаб.
    scale: f32,
    /// Бюджет кадра в миллисекундах (0 — неизвестен, подстройка выключена).
    budget_ms: f32,
    /// Скользящее среднее времени кадра.
    average_ms: f32,
    /// Сколько кадров усреднено (для плавного старта).
    samples: u32,
    /// Не подстраивать чаще, чем раз в N кадров.
    cooldown: u32,
}

impl AdaptiveScale {
    /// Ниже этого масштаба не опускаемся: картинка станет заметно мыльной.
    pub const MIN_SCALE: f32 = 0.35;
    /// Максимум для возврата вверх — верхнюю границу задаёт рецепт.
    const STEP_DOWN: f32 = 0.88;
    const STEP_UP: f32 = 1.05;

    fn new() -> Self {
        Self {
            scale: 1.0,
            budget_ms: 0.0,
            average_ms: 0.0,
            samples: 0,
            cooldown: 0,
        }
    }

    /// Задать бюджет кадра (1000 / fps).
    pub fn set_budget_ms(&mut self, budget: f32) {
        self.budget_ms = budget.max(1.0);
    }

    /// Учесть время кадра и, если пора, подстроить масштаб.
    pub fn note_frame(&mut self, ms: f32) {
        if self.budget_ms <= 0.0 || !ms.is_finite() {
            return;
        }
        // сглаживание: новое значение весит 1/8
        self.average_ms = if self.samples == 0 {
            ms
        } else {
            self.average_ms * 0.875 + ms * 0.125
        };
        self.samples = self.samples.saturating_add(1);
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return;
        }

        if self.average_ms > self.budget_ms * 0.92 && self.scale > Self::MIN_SCALE {
            self.scale = (self.scale * Self::STEP_DOWN).max(Self::MIN_SCALE);
            self.cooldown = 12;
            self.average_ms = 0.0;
            self.samples = 0;
        } else if self.average_ms < self.budget_ms * 0.55 {
            self.scale = (self.scale * Self::STEP_UP).min(1.0);
            self.cooldown = 30;
            self.average_ms = 0.0;
            self.samples = 0;
        }
    }

    /// Текущий масштаб.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Сбросить в исходное состояние (например, при смене рецепта).
    pub fn reset(&mut self) {
        self.scale = 1.0;
        self.average_ms = 0.0;
        self.samples = 0;
        self.cooldown = 0;
    }
}

/// Готовые bind groups для проходов.
struct BindGroups {
    generator: wgpu::BindGroup,
    blur_h: wgpu::BindGroup,
    blur_v: wgpu::BindGroup,
    bloom_h: wgpu::BindGroup,
    bloom_v: wgpu::BindGroup,
    final_pass: wgpu::BindGroup,
}

impl Renderer {
    pub fn new(gpu: Gpu, width: u32, height: u32) -> Result<Self> {
        Self::new_with_options(gpu, width, height, RenderOptions::default())
    }

    pub fn new_with_options(
        gpu: Gpu,
        width: u32,
        height: u32,
        options: RenderOptions,
    ) -> Result<Self> {
        let device = &gpu.device;
        let work_format = if options.low_memory {
            wgpu::TextureFormat::Rgba8Unorm
        } else {
            WORK_FORMAT
        };

        let params_main = uniform_buffer(device, "params-main");
        let params_blur_h = uniform_buffer(device, "params-blur-h");
        let params_blur_v = uniform_buffer(device, "params-blur-v");
        let params_bloom_h = uniform_buffer(device, "params-bloom-h");
        let params_bloom_v = uniform_buffer(device, "params-bloom-v");
        let params_final = uniform_buffer(device, "params-final");

        let palette_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("palette-lut"),
            size: wgpu::Extent3d {
                width: 256,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let palette_view = palette_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let dummy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dummy"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &dummy,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[0, 0, 0, 255],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let dummy_view = dummy.create_view(&wgpu::TextureViewDescriptor::default());

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("wallgen-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wallgen-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wallgen-layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        // Общий модуль: только blur и final. Он маленький и компилируется быстро.
        let mut common_source = String::with_capacity(32 * 1024);
        common_source.push_str(COMMON);
        common_source.push_str(BLUR);
        common_source.push_str(FINAL);
        let common_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wallgen-common"),
            source: wgpu::ShaderSource::Wgsl(common_source.into()),
        });

        let blur_pipeline =
            create_pipeline(device, &layout, &common_module, "fs_blur", work_format, "blur");
        let final_pipeline =
            create_pipeline(device, &layout, &common_module, "fs_final", OUT_FORMAT, "final");

        let (tex_a, view_a) = work_texture(device, width, height, "work-a", work_format);
        let (tex_b, view_b) = work_texture(device, width, height, "work-b", work_format);
        let (glow_tex, glow_view) = work_texture(device, width, height, "glow", work_format);
        let (out_tex, out_view) = out_texture(device, width, height);

        let padded_row = padded_row(width);

        Ok(Self {
            gpu,
            width,
            height,
            work_format,
            params_main,
            params_blur_h,
            params_blur_v,
            params_bloom_h,
            params_bloom_v,
            params_final,
            palette_tex,
            palette_view,
            dummy_view,
            sampler,
            tex_a,
            view_a,
            tex_b,
            view_b,
            glow_tex,
            glow_view,
            out_tex,
            out_view,
            readback: None,
            padded_row,
            bgl,
            common_module,
            generator_pipeline: None,
            blur_pipeline,
            final_pipeline,
            surface_final_pipelines: HashMap::new(),
            layout,
            bind_groups: None,
            palette_key: None,
            adaptive: AdaptiveScale::new(),
            last_scale: 1.0,
        })
    }

    pub fn supports(_kind: GeneratorKind) -> bool {
        true
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn ensure_size(&mut self, width: u32, height: u32) {
        if self.width == width && self.height == height {
            return;
        }
        let device = &self.gpu.device;
        let fmt = self.work_format;
        let (a, va) = work_texture(device, width, height, "work-a", fmt);
        let (b, vb) = work_texture(device, width, height, "work-b", fmt);
        let (g, vg) = work_texture(device, width, height, "glow", fmt);
        let (o, vo) = out_texture(device, width, height);
        self.tex_a = a;
        self.view_a = va;
        self.tex_b = b;
        self.view_b = vb;
        self.glow_tex = g;
        self.glow_view = vg;
        self.out_tex = o;
        self.out_view = vo;
        self.padded_row = padded_row(width);
        // старые буфер чтения и bind groups больше не подходят по размеру
        self.readback = None;
        self.bind_groups = None;
        self.width = width;
        self.height = height;
    }

    /// Статичный кадр без звука.
    pub fn render(&mut self, recipe: &Recipe) -> Result<Vec<u8>> {
        self.render_with_audio(recipe, &AudioState::default(), 0.0)
    }

    /// Кадр в момент времени `t` (секунды от начала анимации).
    pub fn render_at(&mut self, recipe: &Recipe, t: f32) -> Result<Vec<u8>> {
        self.render_with_audio(recipe, &AudioState::default(), t)
    }

    /// Кадр с заданным состоянием звука и временем.
    pub fn render_with_audio(
        &mut self,
        recipe: &Recipe,
        audio: &AudioState,
        t: f32,
    ) -> Result<Vec<u8>> {
        recipe.validate()?;

        let (w, h) = (recipe.output.width, recipe.output.height);
        let max = self.gpu.max_dimension();
        if w > max || h > max {
            anyhow::bail!("размер {w}x{h} превышает лимит GPU {max}");
        }
        self.ensure_size(w, h);
        // пайплайн генератора компилируем один раз (на телефоне это дорого)
        self.ensure_generator(recipe.generator.kind);
        // буфер чтения нужен только для PNG/превью — создаём по требованию
        if self.readback.is_none() {
            self.readback = Some(readback_buffer(&self.gpu.device, self.padded_row, h));
        }

        self.upload_palette(recipe)?;
        self.ensure_bind_groups();

        let device = &self.gpu.device;
        let queue = &self.gpu.queue;

        let time = Params::effective_time(recipe, t);
        let main = Params::from_recipe(recipe, audio, time);
        let mut blur_h = main;
        let mut blur_v = main;
        blur_h.blur_dir = [1.0, 0.0];
        blur_v.blur_dir = [0.0, 1.0];

        let bloom_on = recipe.post.bloom > 0.001;
        let mut bloom_h = main;
        let mut bloom_v = main;
        bloom_h.blur_dir = [1.0, 0.0];
        bloom_v.blur_dir = [0.0, 1.0];
        if bloom_on {
            let base = (w.min(h) as f32) * 0.012;
            bloom_h.blur_radius = base;
            bloom_v.blur_radius = base;
        }

        queue.write_buffer(&self.params_main, 0, bytemuck::bytes_of(&main));
        queue.write_buffer(&self.params_blur_h, 0, bytemuck::bytes_of(&blur_h));
        queue.write_buffer(&self.params_blur_v, 0, bytemuck::bytes_of(&blur_v));
        queue.write_buffer(&self.params_bloom_h, 0, bytemuck::bytes_of(&bloom_h));
        queue.write_buffer(&self.params_bloom_v, 0, bytemuck::bytes_of(&bloom_v));
        // оффскрин: цель совпадает со сценой, кодируем в sRGB сами
        queue.write_buffer(&self.params_final, 0, bytemuck::bytes_of(&main));

        let groups = self.bind_groups.as_ref().context("нет bind groups")?;

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("wallgen-encode"),
        });

        let gen_pipeline = self
            .generator_pipeline
            .as_ref()
            .map(|(_, p)| p)
            .context("нет пайплайна для генератора")?;

        draw_pass(&mut enc, &self.view_a, gen_pipeline, &groups.generator, "generator");

        let iterations = if recipe.blur.radius >= 0.5 {
            recipe.blur.iterations.clamp(1, 8)
        } else {
            0
        };
        for _ in 0..iterations {
            draw_pass(&mut enc, &self.view_b, &self.blur_pipeline, &groups.blur_h, "blur-h");
            draw_pass(&mut enc, &self.view_a, &self.blur_pipeline, &groups.blur_v, "blur-v");
        }

        if bloom_on {
            draw_pass(&mut enc, &self.glow_view, &self.blur_pipeline, &groups.bloom_h, "bloom-h");
            draw_pass(&mut enc, &self.view_b, &self.blur_pipeline, &groups.bloom_v, "bloom-v");
        }

        draw_pass(&mut enc, &self.out_view, &self.final_pipeline, &groups.final_pass, "final");

        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.out_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: self.readback.as_ref().context("нет буфера чтения")?,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );

        queue.submit(Some(enc.finish()));

        let readback = self.readback.as_ref().context("нет буфера чтения")?;
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.gpu
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| anyhow::anyhow!("ошибка ожидания GPU: {e:?}"))?;
        rx.recv()
            .context("канал readback закрыт")?
            .map_err(|e| anyhow::anyhow!("не удалось замапить буфер: {e:?}"))?;

        let data = slice.get_mapped_range()?;
        let row_bytes = (w * 4) as usize;
        let mut out = vec![0u8; row_bytes * h as usize];
        for row in 0..h as usize {
            let src = row * self.padded_row as usize;
            out[row * row_bytes..(row + 1) * row_bytes]
                .copy_from_slice(&data[src..src + row_bytes]);
        }
        drop(data);
        readback.unmap();

        Ok(out)
    }

    /// Отрисовать кадр на поверхность окна/обоев.
    ///
    /// Сцена рисуется в разрешении `power.resolution_scale` (если включён
    /// `adaptive_resolution`), затем апскейлится одним дешёвым проходом.
    /// Возвращает время, использованное для кадра.
    pub fn render_to_view(
        &mut self,
        recipe: &Recipe,
        audio: &AudioState,
        t: f32,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) -> Result<f32> {
        recipe.validate()?;

        let (tw, th) = (recipe.output.width, recipe.output.height);
        let max = self.gpu.max_dimension();
        if tw > max || th > max {
            anyhow::bail!("размер {tw}x{th} превышает лимит GPU {max}");
        }

        let requested = if recipe.power.adaptive_resolution {
            recipe.power.resolution_scale.clamp(0.25, 1.0)
        } else {
            1.0
        };
        // адаптивный масштаб может опуститься ниже запрошенного, но не подняться выше
        let scale = if recipe.power.adaptive_resolution {
            requested.min(self.adaptive.scale())
        } else {
            requested
        };
        let rw = ((tw as f32 * scale).round() as u32).clamp(16, tw);
        let rh = ((th as f32 * scale).round() as u32).clamp(16, th);
        self.last_scale = scale;

        self.ensure_size(rw, rh);

        // внутренний рецепт — в уменьшенном разрешении
        let mut inner = recipe.clone();
        inner.output.width = rw;
        inner.output.height = rh;
        // радиус размытия задан в пикселях полного кадра
        inner.blur.radius *= scale;

        // пайплайны и ресурсы создаём до заимствований device/queue
        self.ensure_surface_final(format);
        self.ensure_generator(inner.generator.kind);
        self.upload_palette(&inner)?;
        self.ensure_bind_groups();

        let device = &self.gpu.device;
        let queue = &self.gpu.queue;

        let time = Params::effective_time(recipe, t);
        // финальный проход всегда пишет sRGB-байты во внутреннюю текстуру
        let mut main = Params::from_recipe(&inner, audio, time);
        main.encode_srgb = 1.0;

        let mut blur_h = main;
        let mut blur_v = main;
        blur_h.blur_dir = [1.0, 0.0];
        blur_v.blur_dir = [0.0, 1.0];

        let bloom_on = inner.post.bloom > 0.001;
        let mut bloom_h = main;
        let mut bloom_v = main;
        bloom_h.blur_dir = [1.0, 0.0];
        bloom_v.blur_dir = [0.0, 1.0];
        if bloom_on {
            let base = (rw.min(rh) as f32) * 0.012;
            bloom_h.blur_radius = base;
            bloom_v.blur_radius = base;
        }

        // Финальный проход пишет прямо в цель нужного размера: у него своё
        // разрешение и своё кодирование. `main` остаётся в разрешении сцены —
        // его читает генератор.
        let mut final_params = main;
        final_params.resolution = [tw as f32, th as f32];
        final_params.src_w = rw as f32;
        final_params.src_h = rh as f32;
        // В sRGB-цель железо кодирует само — иначе двойное кодирование.
        final_params.encode_srgb = if format.is_srgb() { 0.0 } else { 1.0 };

        queue.write_buffer(&self.params_main, 0, bytemuck::bytes_of(&main));
        queue.write_buffer(&self.params_blur_h, 0, bytemuck::bytes_of(&blur_h));
        queue.write_buffer(&self.params_blur_v, 0, bytemuck::bytes_of(&blur_v));
        queue.write_buffer(&self.params_bloom_h, 0, bytemuck::bytes_of(&bloom_h));
        queue.write_buffer(&self.params_bloom_v, 0, bytemuck::bytes_of(&bloom_v));
        queue.write_buffer(&self.params_final, 0, bytemuck::bytes_of(&final_params));

        let groups = self.bind_groups.as_ref().context("нет bind groups")?;

        let final_surface = self
            .surface_final_pipelines
            .get(&format)
            .context("нет финального пайплайна поверхности")?;

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("wallgen-surface"),
        });

        let gen_pipeline = self
            .generator_pipeline
            .as_ref()
            .map(|(_, p)| p)
            .context("нет пайплайна для генератора")?;

        draw_pass(&mut enc, &self.view_a, gen_pipeline, &groups.generator, "generator");

        let iterations = if inner.blur.radius >= 0.5 {
            inner.blur.iterations.clamp(1, 8)
        } else {
            0
        };
        for _ in 0..iterations {
            draw_pass(&mut enc, &self.view_b, &self.blur_pipeline, &groups.blur_h, "blur-h");
            draw_pass(&mut enc, &self.view_a, &self.blur_pipeline, &groups.blur_v, "blur-v");
        }
        if bloom_on {
            draw_pass(&mut enc, &self.glow_view, &self.blur_pipeline, &groups.bloom_h, "bloom-h");
            draw_pass(&mut enc, &self.view_b, &self.blur_pipeline, &groups.bloom_v, "bloom-v");
        }

        draw_pass(&mut enc, target, final_surface, &groups.final_pass, "final");

        queue.submit(Some(enc.finish()));
        Ok(time)
    }

    fn bind_group(
        &self,
        params: &wgpu::Buffer,
        input: &wgpu::TextureView,
        bloom: &wgpu::TextureView,
        label: &str,
    ) -> wgpu::BindGroup {
        self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.palette_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(input),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(bloom),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }
}

impl Renderer {
    /// Задать бюджет кадра в миллисекундах — включает адаптивное разрешение.
    pub fn set_frame_budget(&mut self, budget_ms: f32) {
        self.adaptive.set_budget_ms(budget_ms);
    }

    /// Сообщить время последнего кадра (мс). Масштаб подстроится сам.
    pub fn note_frame_time(&mut self, ms: f32) {
        self.adaptive.note_frame(ms);
    }

    /// Масштаб, с которым отрисован последний кадр (для диагностики).
    pub fn effective_scale(&self) -> f32 {
        self.last_scale
    }

    /// Сбросить адаптивный масштаб.
    pub fn reset_adaptive(&mut self) {
        self.adaptive.reset();
    }

    /// Загрузить палитру, только если она изменилась.
    fn upload_palette(&mut self, recipe: &Recipe) -> Result<()> {
        let key = format!("{:?}|{}", recipe.colors.palette, recipe.colors.reverse);
        if self.palette_key.as_deref() == Some(key.as_str()) {
            return Ok(());
        }
        let lut = palette::lut_for(&recipe.colors.palette, recipe.colors.reverse)?;
        self.gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.palette_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &lut,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(256 * 4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 256,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        self.palette_key = Some(key);
        Ok(())
    }

    /// Создать bind groups, если их ещё нет или сменились текстуры.
    fn ensure_bind_groups(&mut self) {
        if self.bind_groups.is_some() {
            return;
        }
        let generator =
            self.bind_group(&self.params_main, &self.dummy_view, &self.dummy_view, "bg-gen");
        let blur_h =
            self.bind_group(&self.params_blur_h, &self.view_a, &self.dummy_view, "bg-blur-h");
        let blur_v =
            self.bind_group(&self.params_blur_v, &self.view_b, &self.dummy_view, "bg-blur-v");
        let bloom_h =
            self.bind_group(&self.params_bloom_h, &self.view_a, &self.dummy_view, "bg-bloom-h");
        let bloom_v =
            self.bind_group(&self.params_bloom_v, &self.glow_view, &self.dummy_view, "bg-bloom-v");
        let final_pass =
            self.bind_group(&self.params_final, &self.view_a, &self.view_b, "bg-final");
        self.bind_groups = Some(BindGroups {
            generator,
            blur_h,
            blur_v,
            bloom_h,
            bloom_v,
            final_pass,
        });
    }

    /// Скомпилировать пайплайн генератора, если он ещё не собран.
    ///
    /// Модуль собирается из общего кода и одного генератора — это в разы
    /// быстрее, чем компилировать все 14 сразу.
    fn ensure_generator(&mut self, kind: GeneratorKind) {
        if let Some((current, _)) = &self.generator_pipeline {
            if *current == kind {
                return;
            }
        }
        let mut source = String::with_capacity(64 * 1024);
        source.push_str(COMMON);
        source.push_str(generator_source(kind));
        let module = self
            .gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("wallgen-generator"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let pipeline = create_pipeline(
            &self.gpu.device,
            &self.layout,
            &module,
            kind.shader_entry(),
            self.work_format,
            kind.name(),
        );
        self.generator_pipeline = Some((kind, pipeline));
    }

    /// Финальный проход под формат поверхности (создаётся один раз на формат).
    fn ensure_surface_final(&mut self, format: wgpu::TextureFormat) {
        if !self.surface_final_pipelines.contains_key(&format) {
            let mut source = String::with_capacity(32 * 1024);
            source.push_str(COMMON);
            source.push_str(FINAL);
            let module = self
                .gpu
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("surface-final"),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
            let pipeline = create_pipeline(
                &self.gpu.device,
                &self.layout,
                &module,
                "fs_final",
                format,
                "final-surface",
            );
            self.surface_final_pipelines.insert(format, pipeline);
        }
    }
}

/// Исходник одного генератора.
fn generator_source(kind: GeneratorKind) -> &'static str {
    match kind {
        GeneratorKind::Ribbon => GEN_RIBBON,
        GeneratorKind::Mesh => GEN_MESH,
        GeneratorKind::Marble => GEN_MARBLE,
        GeneratorKind::Neon => GEN_NEON,
        GeneratorKind::Celestial => GEN_CELESTIAL,
        GeneratorKind::Geometry => GEN_GEOMETRY,
        GeneratorKind::Nebula => GEN_NEBULA,
        GeneratorKind::Liquid => GEN_LIQUID,
        GeneratorKind::Strands => GEN_STRANDS,
        GeneratorKind::Contour => GEN_CONTOUR,
        GeneratorKind::Waves => GEN_WAVES,
        GeneratorKind::Prism => GEN_PRISM,
        GeneratorKind::Halftone => GEN_HALFTONE,
        GeneratorKind::Spiral => GEN_SPIRAL,
    }
}

fn padded_row(width: u32) -> u32 {
    let row = width * 4;
    row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT
}

fn uniform_buffer(device: &wgpu::Device, label: &str) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: std::mem::size_of::<Params>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn readback_buffer(device: &wgpu::Device, padded_row: u32, height: u32) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (padded_row as u64) * (height as u64),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

fn work_texture(
    device: &wgpu::Device,
    w: u32,
    h: u32,
    label: &str,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn out_texture(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("output"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OUT_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    entry: &str,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn draw_pass(
    enc: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bg: &wgpu::BindGroup,
    label: &str,
) {
    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bg, &[]);
    pass.draw(0..3, 0..1);
}

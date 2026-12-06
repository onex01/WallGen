//! Android-мост: живые обои через `WallpaperService` + wgpu.
//!
//! Kotlin-сторона вызывает:
//! - `nativeCreate(configToml) -> Long` — создать движок;
//! - `nativeAttachSurface(handle, surface) -> Boolean` — привязать `android.view.Surface`;
//! - `nativeResize(handle, width, height)` — сообщить размер;
//! - `nativeDraw(handle, timeSeconds)` — нарисовать кадр;
//! - `nativeSetAudio(handle, bass, mid, treble, level, beat, beatPhase)` — данные звука;
//! - `nativeDestroy(handle)` — освободить.

use std::sync::Mutex;

use anyhow::{Context, Result};
use jni::objects::JObject;
use jni::sys::{jdouble, jfloat, jlong};
use jni::JNIEnv;
use wallgen_audio::ExternalCapture;
use wallgen_core::render::{AudioState, RenderOptions, Renderer};
use wallgen_core::{raw_window_handle, wgpu, Gpu, Recipe};

unsafe extern "C" {
    /// NDK: получить `ANativeWindow*` из `jobject` типа `android.view.Surface`.
    fn ANativeWindow_fromSurface(
        env: *mut std::ffi::c_void,
        surface: *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void;

    /// NDK: размеры буфера окна.
    fn ANativeWindow_getWidth(window: *mut std::ffi::c_void) -> i32;
    fn ANativeWindow_getHeight(window: *mut std::ffi::c_void) -> i32;

    /// NDK: освободить `ANativeWindow*`.
    #[allow(dead_code)]
    fn ANativeWindow_release(window: *mut std::ffi::c_void);
}

/// Обёртка над `ANativeWindow*`, чтобы структура была `Send`.
#[derive(Copy, Clone)]
struct NativeWindowPtr(#[allow(dead_code)] *mut std::ffi::c_void);
unsafe impl Send for NativeWindowPtr {}

/// Живой движок обоев.
struct Engine {
    renderer: Renderer,
    recipe: Recipe,
    surface: Option<wgpu::Surface<'static>>,
    config: Option<wgpu::SurfaceConfiguration>,
    audio: AudioState,
    capture: Option<std::sync::Arc<ExternalCapture>>,
    width: u32,
    height: u32,
    /// Держим указатель, чтобы освободить его при отвязке.
    native_window: Option<NativeWindowPtr>,
}

fn frame_interval_ms_for(recipe: &Recipe, powersave: bool) -> i32 {
    use wallgen_core::recipe::{PowerAction, PowerCondition};
    let p = &recipe.power;
    let mut fps = if powersave {
        p.fps_powersave
    } else {
        p.fps_active
    };
    for rule in &p.rules {
        if !powersave {
            continue;
        }
        match (&rule.when, &rule.action) {
            (PowerCondition::OnBattery | PowerCondition::Silence, PowerAction::Throttle) => {
                fps = fps.min(p.fps_powersave)
            }
            (_, PowerAction::SetFps(v)) => fps = fps.min(*v),
            _ => {}
        }
    }
    let lo = p.fps_min.min(p.fps_max).max(1);
    let fps = fps.clamp(lo, p.fps_max.max(1));
    (1000 / fps.max(1)) as i32
}

#[cfg(test)]
mod tests {
    use super::frame_interval_ms_for;
    use wallgen_core::Recipe;

    #[test]
    fn active_fps_setting_controls_frame_interval() {
        let mut recipe = Recipe::default();
        recipe.power.fps_active = 5;
        recipe.power.fps_min = 1;
        recipe.power.fps_max = 120;
        assert_eq!(frame_interval_ms_for(&recipe, false), 200);

        recipe.power.fps_active = 60;
        recipe.power.fps_min = 10;
        assert_eq!(frame_interval_ms_for(&recipe, false), 16);
    }

    #[test]
    fn powersave_fps_respects_configured_bounds_and_rules() {
        let mut recipe = Recipe::default();
        recipe.power.fps_powersave = 30;
        recipe.power.fps_min = 10;
        recipe.power.fps_max = 120;
        assert_eq!(frame_interval_ms_for(&recipe, true), 33);

        recipe.power.fps_min = 40;
        assert_eq!(frame_interval_ms_for(&recipe, true), 25);
    }
}

/// Захваты звука из Kotlin (`AudioPlaybackCapture`). Живут в общем списке.
static CAPTURES: Mutex<Vec<(u64, std::sync::Arc<ExternalCapture>)>> = Mutex::new(Vec::new());
static NEXT_CAPTURE: Mutex<u64> = Mutex::new(1);

/// Глобальный список движков: JNI-указатели не должны пересекаться.
static ENGINES: Mutex<Vec<(u64, Engine)>> = Mutex::new(Vec::new());

/// Записать строку в logcat (`adb logcat -s wallgen`).
fn log_i(message: &str) {
    use std::ffi::CString;
    let Ok(text) = CString::new(message.replace('\0', " ")) else {
        return;
    };
    let Ok(tag) = CString::new("wallgen") else {
        return;
    };
    unsafe {
        log_print(
            ANDROID_LOG_INFO,
            tag.as_ptr(),
            b"%s\0".as_ptr() as *const std::ffi::c_char,
            text.as_ptr(),
        );
    }
}

const ANDROID_LOG_INFO: i32 = 4;

unsafe extern "C" {
    #[link_name = "__android_log_print"]
    fn log_print(prio: i32, tag: *const std::ffi::c_char, fmt: *const std::ffi::c_char, ...)
        -> i32;
}

/// Оффскрин-рендерер для превью, миниатюр и статичных обоев.
static OFFSCREEN: Mutex<Option<Renderer>> = Mutex::new(None);
/// Экономить память (телефоны с 2–3 ГБ ОЗУ).
static LOW_MEMORY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static NEXT_ID: Mutex<u64> = Mutex::new(1);

fn store(engine: Engine) -> u64 {
    let mut id = NEXT_ID.lock().unwrap_or_else(|e| e.into_inner());
    let handle = *id;
    *id += 1;
    drop(id);
    let mut list = ENGINES.lock().unwrap_or_else(|e| e.into_inner());
    list.push((handle, engine));
    handle
}

fn with_engine<R>(handle: u64, f: impl FnOnce(&mut Engine) -> R) -> Option<R> {
    let mut list = ENGINES.lock().unwrap_or_else(|e| e.into_inner());
    list.iter_mut().find(|(id, _)| *id == handle).map(|(_, e)| f(e))
}

fn remove_engine(handle: u64) {
    let mut list = ENGINES.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|(id, _)| *id != handle);
}

impl Engine {
    fn new(recipe: Recipe, low_memory: bool) -> Result<Self> {
        // На Android поверхности нужен display handle — передаём его явно.
        let display = raw_window_handle::RawDisplayHandle::Android(
            raw_window_handle::AndroidDisplayHandle::new(),
        );
        let gpu = Self::create_gpu(display)?;
        log_i(&format!(
            "GPU: {} ({:?}, {:?})",
            gpu.info.name, gpu.info.backend, gpu.info.device_type
        ));
        let renderer = Renderer::new_with_options(
            gpu,
            recipe.output.width,
            recipe.output.height,
            RenderOptions { low_memory },
        )?;
        Ok(Self {
            renderer,
            recipe,
            surface: None,
            config: None,
            audio: AudioState::default(),
            capture: None,
            width: 0,
            height: 0,
            native_window: None,
        })
    }

    /// Создать surface из Java `android.view.Surface` через NDK API
    /// `ANativeWindow_fromSurface` (публичный, в отличие от `getNativeObject`).
    fn attach_surface(&mut self, env: &mut JNIEnv, surface_obj: &JObject) -> Result<()> {
        use raw_window_handle::{AndroidNdkWindowHandle, RawWindowHandle};

        unsafe {
            let raw_env = env.get_raw() as *mut std::ffi::c_void;
            let raw_surface = surface_obj.as_raw() as *mut std::ffi::c_void;
            let native_ptr = ANativeWindow_fromSurface(raw_env, raw_surface);
            let native = std::ptr::NonNull::new(native_ptr)
                .context("ANativeWindow_fromSurface вернул null")?;
            self.native_window = Some(NativeWindowPtr(native_ptr));
            let bw = ANativeWindow_getWidth(native_ptr);
            let bh = ANativeWindow_getHeight(native_ptr);
            log(
                env,
                &format!("ANativeWindow buffer = {bw}x{bh}"),
            );

            let handle = AndroidNdkWindowHandle::new(native);
            let surface = self
                .renderer
                .gpu
                .instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: None,
                    raw_window_handle: RawWindowHandle::AndroidNdk(handle),
                })
                .context("не удалось создать поверхность Vulkan для Surface")?;

            // поверхность должна жить дольше создания — она у нас в поле структуры
            let surface: wgpu::Surface<'static> = std::mem::transmute(surface);
            self.surface = Some(surface);
        }
        Ok(())
    }

    fn configure(&mut self, width: u32, height: u32) -> Result<()> {
        let Some(surface) = &self.surface else {
            return Ok(());
        };
        let caps = surface.get_capabilities(&self.renderer.gpu.adapter);
        let Some(format) = caps.formats.iter().copied().find(|f| f.is_srgb()) else {
            return Ok(());
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(16),
            height: height.max(16),
            // Обои сами выдерживают паузу между кадрами, поэтому ждать vsync
            // не нужно: Fifo на PowerVR добавляет до 16 мс к каждому кадру.
            present_mode: wgpu::PresentMode::AutoNoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 3,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&self.renderer.gpu.device, &config);
        self.config = Some(config);
        self.width = width;
        self.height = height;

        // разрешение генерации подгоняем под экран (с учётом плотности)
        self.recipe.output.width = width.max(16);
        self.recipe.output.height = height.max(16);
        Ok(())
    }

    /// Создать GPU-контекст с выбором backend'а.
    ///
    /// На слабых устройствах (PowerVR, Mali-400) Vulkan-драйвер тратит
    /// десятки миллисекунд CPU на кадр, а GLES справляется быстрее.
    /// Порядок можно переопределить переменной `WALLGEN_BACKEND`
    /// (`vulkan`, `gl`, `any`).
    fn create_gpu(display: raw_window_handle::RawDisplayHandle) -> Result<Gpu> {
        let choice = std::env::var("WALLGEN_BACKEND").unwrap_or_default();
        let attempts: &[(&str, wgpu::Backends)] = match choice.as_str() {
            "vulkan" => &[("vulkan", wgpu::Backends::VULKAN)],
            "gl" | "gles" => &[("gl", wgpu::Backends::GL)],
            "any" => &[("any", wgpu::Backends::all())],
            _ => &[
                ("gl", wgpu::Backends::GL),
                ("vulkan", wgpu::Backends::VULKAN),
            ],
        };

        let mut last_error = None;
        for (name, backends) in attempts {
            match Gpu::new_with_display_and_backends(display, *backends) {
                Ok(gpu) => {
                    log_i(&format!("backend: {name}"));
                    return Ok(gpu);
                }
                Err(e) => {
                    log_i(&format!("backend {name} недоступен: {e}"));
                    last_error = Some(e);
                }
            }
        }
        Err(last_error.unwrap_or_else(|| anyhow::anyhow!("нет ни GL, ни Vulkan")))
    }

    /// Интервал между кадрами в миллисекундах с учётом `[power]`.
    ///
    /// Kotlin спрашивает это вместо жёстких 16 мс — иначе телефон всегда
    /// рендерит 60 fps и греется.
    fn frame_interval_ms(&self, powersave: bool) -> i32 {
        frame_interval_ms_for(&self.recipe, powersave)
    }

    /// Заменить рецепт на лету (превью и смена настроек без пересоздания GPU).
    fn set_recipe(&mut self, toml: &str) -> Result<()> {
        let mut recipe = Recipe::from_toml(toml)?;
        if let Some(config) = &self.config {
            recipe.output.width = config.width;
            recipe.output.height = config.height;
        }
        recipe.animation.enabled = true;
        self.recipe = recipe;
        Ok(())
    }

    fn draw(&mut self, t: f32) -> Result<()> {
        if let Some(cap) = &self.capture {
            let s = cap.spectrum.get();
            self.audio = AudioState {
                bass: s.bass,
                mid: s.mid,
                treble: s.treble,
                level: s.level,
                beat: s.beat,
                beat_phase: s.beat_phase,
                silence: s.silence,
            };
        }
        let Some(surface) = &self.surface else {
            return Ok(());
        };
        let Some(config) = &self.config else {
            return Ok(());
        };

        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => f,
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(())
            }
            other => anyhow::bail!("не удалось получить кадр поверхности: {other:?}"),
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut recipe = self.recipe.clone();
        recipe.output.width = config.width;
        recipe.output.height = config.height;

        // бюджет кадра из рецепта — включает адаптивное разрешение
        let fps = self.recipe.power.fps_active.max(1);
        self.renderer.set_frame_budget(1000.0 / fps as f32);

        let started = std::time::Instant::now();
        self.renderer
            .render_to_view(&recipe, &self.audio, t, &view, config.format)?;
        self.renderer.gpu.queue.present(frame);
        self.renderer
            .note_frame_time(started.elapsed().as_secs_f32() * 1000.0);
        Ok(())
    }
}

// ---------------------------------------------------------------- JNI

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JObject,
    config: jni::objects::JString<'local>,
    low_memory: jni::sys::jboolean,
) -> jlong {
    let toml: String = match env.get_string(&config) {
        Ok(s) => s.into(),
        Err(_) => return 0,
    };

    let recipe = match Recipe::from_toml(&toml) {
        Ok(r) => r,
        Err(e) => {
            log(&mut env, &format!("wallgen: bad recipe: {e}"));
            return 0;
        }
    };

    match Engine::new(recipe, low_memory != 0) {
        Ok(engine) => store(engine) as jlong,
        Err(e) => {
            log(&mut env, &format!("wallgen: init failed: {e}"));
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeAttachSurface<'local>(
    mut env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
    surface: JObject<'local>,
) -> jni::sys::jboolean {
    let result = with_engine(handle as u64, |e| e.attach_surface(&mut env, &surface));
    match result {
        Some(Ok(())) => 1,
        Some(Err(e)) => {
            log(&mut env, &format!("attach_surface failed: {e:?}"));
            0
        }
        None => {
            log(&mut env, "attach_surface: engine not found");
            0
        }
    }
}

/// Интервал кадра в миллисекундах: 0 — рисовать не нужно.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeFrameIntervalMs<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
    powersave: jni::sys::jboolean,
) -> jni::sys::jint {
    with_engine(handle as u64, |e| e.frame_interval_ms(powersave != 0))
        .unwrap_or(16)
        .max(0)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeResize<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
    width: jni::sys::jint,
    height: jni::sys::jint,
) {
    let _ = with_engine(handle as u64, |e| e.configure(width as u32, height as u32));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeDraw<'local>(
    mut env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
    time_secs: jdouble,
) {
    let result = with_engine(handle as u64, |e| e.draw(time_secs as f32));
    if let Some(Err(e)) = result {
        log(&mut env, &format!("wallgen: draw error: {e}"));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeSetAudio<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
    bass: jfloat,
    mid: jfloat,
    treble: jfloat,
    level: jfloat,
    beat: jfloat,
    beat_phase: jfloat,
) {
    let _ = with_engine(handle as u64, |e| {
        e.audio = AudioState {
            bass,
            mid,
            treble,
            level,
            beat,
            beat_phase,
            silence: if level < 0.04 { 1.0 } else { 0.0 },
        };
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeDestroy<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
) {
    remove_engine(handle as u64);
}

fn log(env: &mut JNIEnv, msg: &str) {
    if let Ok(s) = env.new_string(msg) {
        if let Ok(class) = env.find_class("android/util/Log") {
            let _ = env.call_static_method(
                class,
                "i",
                "(Ljava/lang/String;Ljava/lang/String;)I",
                &[
                    jni::objects::JValue::Object(&env.new_string("wallgen").unwrap()),
                    jni::objects::JValue::Object(&s),
                ],
            );
        }
    }
    eprintln!("{msg}");
}

// ---------------------------------------------------------------- звук

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_AudioBridge_nativeCreate<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    sample_rate: jni::sys::jint,
    attack: jfloat,
    release: jfloat,
) -> jlong {
    let cap = std::sync::Arc::new(ExternalCapture::new(sample_rate as u32, attack, release));
    let mut id = NEXT_CAPTURE.lock().unwrap_or_else(|e| e.into_inner());
    let handle = *id;
    *id += 1;
    drop(id);

    let mut list = CAPTURES.lock().unwrap_or_else(|e| e.into_inner());
    list.push((handle, cap));
    handle as jlong
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_AudioBridge_nativeFeed<'local>(
    env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
    samples: jni::objects::JShortArray<'local>,
    channels: jni::sys::jint,
) {
    let len = match env.get_array_length(&samples) {
        Ok(l) => l as usize,
        Err(_) => return,
    };
    let mut buf = vec![0i16; len];
    if env.get_short_array_region(&samples, 0, &mut buf).is_err() {
        return;
    }
    let floats: Vec<f32> = buf.iter().map(|&v| v as f32 / 32768.0).collect();

    let list = CAPTURES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, cap)) = list.iter().find(|(id, _)| *id == handle as u64) {
        cap.feed_interleaved(&floats, channels.max(1) as usize);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_AudioBridge_nativeSpectrum<'local>(
    env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
) -> jni::objects::JFloatArray<'local> {
    let values = {
        let list = CAPTURES.lock().unwrap_or_else(|e| e.into_inner());
        list.iter()
            .find(|(id, _)| *id == handle as u64)
            .map(|(_, cap)| {
                let s = cap.spectrum.get();
                vec![s.bass, s.mid, s.treble, s.level, s.beat, s.beat_phase, s.silence]
            })
            .unwrap_or_else(|| vec![0.0; 7])
    };

    match env.new_float_array(7) {
        Ok(arr) => {
            let _ = env.set_float_array_region(&arr, 0, &values);
            arr
        }
        Err(_) => jni::objects::JFloatArray::default(),
    }
}

/// Обновить параметры сглаживания и усиления анализатора.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_AudioBridge_nativeSetBehaviour<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
    attack: jfloat,
    release: jfloat,
    auto_gain: jni::sys::jboolean,
    gain: jfloat,
) {
    let list = CAPTURES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, cap)) = list.iter().find(|(id, _)| *id == handle as u64) {
        cap.set_full_behaviour(attack, release, auto_gain != 0, gain);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_AudioBridge_nativeDestroy<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
) {
    let mut list = CAPTURES.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|(id, _)| *id != handle as u64);
}

/// Привязать захват звука к движку обоев (0 — отвязать).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeBindAudio<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    engine: jlong,
    capture: jlong,
) {
    let cap = {
        let list = CAPTURES.lock().unwrap_or_else(|e| e.into_inner());
        list.iter()
            .find(|(id, _)| *id == capture as u64)
            .map(|(_, c)| c.clone())
    };
    let _ = with_engine(engine as u64, |e| e.capture = cap);
}

// ---------------------------------------------------------------- оффскрин

/// Отрисовать кадр в RGBA-байты. Используется для миниатюр и статичных обоев.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeRenderArgb<'local>(
    mut env: JNIEnv<'local>,
    _class: JObject,
    toml: jni::objects::JString<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
    time: jdouble,
) -> jni::objects::JIntArray<'local> {
    let empty = || jni::objects::JIntArray::default();

    let toml: String = match env.get_string(&toml) {
        Ok(s) => s.into(),
        Err(e) => {
            log(&mut env, &format!("nativeRenderArgb: bad toml {e}"));
            return empty();
        }
    };

    let w = width.clamp(16, 4096) as u32;
    let h = height.clamp(16, 4096) as u32;
    // для миниатюр отключаем тяжёлое размытие — визуально неотличимо, но в разы быстрее
    let thumb = w <= 512 && h <= 512;

    let mut recipe = match Recipe::from_toml(&toml) {
        Ok(r) => r,
        Err(e) => {
            log(&mut env, &format!("nativeRenderArgb: {e}"));
            return empty();
        }
    };
    recipe.output.width = w;
    recipe.output.height = h;
    if thumb && recipe.blur.radius > 0.0 {
        recipe.blur.radius = (recipe.blur.radius * 0.25).max(1.0);
        recipe.blur.iterations = 1;
    }

    let bytes = {
        let mut guard = OFFSCREEN.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            let low = LOW_MEMORY.load(std::sync::atomic::Ordering::Relaxed);
            match Gpu::new_headless().and_then(|g| {
                Renderer::new_with_options(g, w, h, RenderOptions { low_memory: low })
            }) {
                Ok(r) => *guard = Some(r),
                Err(e) => {
                    log(&mut env, &format!("nativeRenderArgb: gpu {e}"));
                    return empty();
                }
            }
        }
        let renderer = guard.as_mut().unwrap();
        match renderer.render_with_audio(&recipe, &AudioState::default(), time as f32) {
            Ok(px) => px,
            Err(e) => {
                log(&mut env, &format!("nativeRenderArgb: render {e}"));
                return empty();
            }
        }
    };

    // RGBA -> ARGB (int), как ждёт Bitmap.createBitmap
    let mut argb = Vec::with_capacity((w * h) as usize);
    for chunk in bytes.chunks_exact(4) {
        let a = chunk[3] as u32;
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        argb.push(((a << 24) | (r << 16) | (g << 8) | b) as i32);
    }

    match env.new_int_array(argb.len() as i32) {
        Ok(arr) => {
            if env.set_int_array_region(&arr, 0, &argb).is_err() {
                return empty();
            }
            arr
        }
        Err(_) => empty(),
    }
}

/// Текущий рабочий масштаб рендера (для диагностики адаптивного разрешения).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeRenderScale<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
) -> jni::sys::jfloat {
    with_engine(handle as u64, |e| e.renderer.effective_scale()).unwrap_or(1.0)
}

/// Задать режим экономии памяти для оффскрин-рендера (превью, миниатюры).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeSetLowMemory<'local>(
    _env: JNIEnv<'local>,
    _class: JObject,
    low: jni::sys::jboolean,
) {
    LOW_MEMORY.store(low != 0, std::sync::atomic::Ordering::Relaxed);
    // сбрасываем кэш, чтобы следующий кадр создался в новом формате
    let mut guard = OFFSCREEN.lock().unwrap_or_else(|e| e.into_inner());
    *guard = None;
}

/// Обновить рецепт у запущенного движка обоев.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeSetRecipe<'local>(
    mut env: JNIEnv<'local>,
    _class: JObject,
    handle: jlong,
    toml: jni::objects::JString<'local>,
) -> jni::sys::jboolean {
    let toml: String = match env.get_string(&toml) {
        Ok(s) => s.into(),
        Err(_) => return 0,
    };
    match with_engine(handle as u64, |e| e.set_recipe(&toml)) {
        Some(Ok(())) => 1,
        Some(Err(e)) => {
            log(&mut env, &format!("setRecipe: {e}"));
            0
        }
        None => 0,
    }
}

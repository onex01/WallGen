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
use wallgen_core::render::{AudioState, Renderer};
use wallgen_core::{raw_window_handle, wgpu, Gpu, Recipe};

unsafe extern "C" {
    /// NDK: получить `ANativeWindow*` из `jobject` типа `android.view.Surface`.
    fn ANativeWindow_fromSurface(
        env: *mut std::ffi::c_void,
        surface: *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void;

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

/// Захваты звука из Kotlin (`AudioPlaybackCapture`). Живут в общем списке.
static CAPTURES: Mutex<Vec<(u64, std::sync::Arc<ExternalCapture>)>> = Mutex::new(Vec::new());
static NEXT_CAPTURE: Mutex<u64> = Mutex::new(1);

/// Глобальный список движков: JNI-указатели не должны пересекаться.
static ENGINES: Mutex<Vec<(u64, Engine)>> = Mutex::new(Vec::new());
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
    fn new(recipe: Recipe) -> Result<Self> {
        // На Android поверхности нужен display handle — передаём его явно.
        let gpu = Gpu::new_with_display(raw_window_handle::RawDisplayHandle::Android(
            raw_window_handle::AndroidDisplayHandle::new(),
        ))?;
        let renderer = Renderer::new(gpu, recipe.output.width, recipe.output.height)?;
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
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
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

        self.renderer
            .render_to_view(&recipe, &self.audio, t, &view, config.format)?;

        self.renderer.gpu.queue.present(frame);
        Ok(())
    }
}

// ---------------------------------------------------------------- JNI

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_wallgen_live_WallgenNative_nativeCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JObject,
    config: jni::objects::JString<'local>,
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

    match Engine::new(recipe) {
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

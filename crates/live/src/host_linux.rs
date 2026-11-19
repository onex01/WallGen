//! Хост Linux: окно-обои на X11 (`_NET_WM_WINDOW_TYPE_DESKTOP`).
//!
//! На Wayland (wlroots, KDE Plasma 6) используется тот же winit-путь:
//! окно создаётся как обычное, а композитор кладёт его на слой обоев
//! через `_NET_WM_WINDOW_TYPE_DESKTOP`-эквивалент, если поддерживает.
//!
//! GNOME Wayland живые обои не поддерживает — об этом сообщаем явно.

use std::path::PathBuf;

use anyhow::Result;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Fullscreen, Window, WindowId, WindowLevel};

use crate::power::HostState;
use crate::{LiveConfig, LiveRuntime};

/// Запустить живые обои на Linux.
pub fn run(config: LiveConfig) -> Result<()> {
    let mut runtime = LiveRuntime::new(config.recipe, config.fps_override)?;

    // отладочный режим: сохранить один кадр и выйти
    if let Some(path) = config.output {
        runtime.save_frame(&path)?;
        return Ok(());
    }

    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = LiveApp {
        runtime: Some(runtime),
        window: None,
        state: HostState::default(),
        started: std::time::Instant::now(),
    };

    event_loop.run_app(&mut app)?;
    Ok(())
}

struct LiveApp {
    runtime: Option<LiveRuntime>,
    window: Option<std::sync::Arc<Window>>,
    state: HostState,
    started: std::time::Instant,
}

impl ApplicationHandler for LiveApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };

        let (w, h) = crate::power::primary_screen_size().unwrap_or((1920, 1080));

        let attrs = Window::default_attributes()
            .with_title("wallgen-live")
            .with_inner_size(winit::dpi::PhysicalSize::new(w, h))
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnBottom)
            .with_fullscreen(Some(Fullscreen::Borderless(None)));

        let window = match event_loop.create_window(attrs) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("не удалось создать окно: {e}");
                event_loop.exit();
                return;
            }
        };

        // подсказки оконному менеджеру: окно «обоев», под всеми окнами
        set_desktop_window_hint(&window);

        let window = std::sync::Arc::new(window);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            display: Some(Box::new(DisplayHolder(window.clone()))),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let surface = match instance.create_surface(window.clone()) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("не удалось создать поверхность: {e}");
                event_loop.exit();
                return;
            }
        };
        let surface: wgpu::Surface<'static> = unsafe { std::mem::transmute(surface) };

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }));

        let adapter = match adapter {
            Ok(a) => a,
            Err(e) => {
                eprintln!("нет подходящего GPU-адаптера: {e}");
                event_loop.exit();
                return;
            }
        };

        let (device, queue) = match pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("wallgen-live"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        })) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("не удалось создать устройство: {e}");
                event_loop.exit();
                return;
            }
        };

        let gpu = wallgen_core::Gpu {
            info: adapter.get_info(),
            instance,
            adapter,
            device,
            queue,
        };

        let renderer = match wallgen_core::Renderer::new(gpu, w, h) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("ошибка рендера: {e}");
                event_loop.exit();
                return;
            }
        };

        let caps = surface.get_capabilities(&renderer.gpu.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&renderer.gpu.device, &config);

        runtime.renderer = Some(renderer);
        runtime.surface = Some(surface);
        runtime.config = Some(config);
        runtime.start_audio();

        self.window = Some(window);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if let Some(rt) = self.runtime.as_mut() {
                    rt.poll_audio();
                    update_power_state(&mut self.state, rt);
                    if rt.wants_frame(&self.state) && !self.state.screen_off {
                        rt.tick_time();
                        if let Err(e) = rt.draw_surface() {
                            eprintln!("кадр: {e}");
                        }
                    }
                }
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(win) = &self.window {
            win.request_redraw();
        }
    }
}

/// Проверить условия энергосбережения (без внешних крейтов).
fn update_power_state(state: &mut HostState, runtime: &LiveRuntime) {
    let mut s = HostState::default();

    #[cfg(target_os = "linux")]
    {
        s.on_battery = linux_on_battery();
        s.screen_off = linux_screen_off();
    }

    // «тишина» => энергосбережение
    let silence_rule_secs = runtime
        .recipe
        .power
        .rules
        .iter()
        .find(|r| matches!(r.when, wallgen_core::recipe::PowerCondition::Silence))
        .map(|r| r.secs)
        .unwrap_or(0.0);
    if silence_rule_secs > 0.0 && runtime.audio_state.silence > 0.5 {
        s.powersave = true;
    }

    if s.on_battery {
        s.powersave = true;
    }

    *state = s;
}

#[cfg(target_os = "linux")]
fn linux_on_battery() -> bool {
    // /sys/class/power_supply/*/type == Battery && online == 0 у адаптера
    let base = std::path::Path::new("/sys/class/power_supply");
    let Ok(entries) = std::fs::read_dir(base) else {
        return false;
    };
    let mut has_battery = false;
    for e in entries.flatten() {
        let path = e.path();
        let read = |name: &str| std::fs::read_to_string(path.join(name)).unwrap_or_default();
        if read("type").trim() == "Battery" {
            has_battery = true;
        }
    }
    if !has_battery {
        return false;
    }
    // ноутбук: если адаптер не в сети — на батарее
    for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
        let path = e.path();
        let read = |name: &str| std::fs::read_to_string(path.join(name)).unwrap_or_default();
        if read("type").trim() == "Mains" && read("online").trim() == "1" {
            return false;
        }
    }
    true
}

#[cfg(target_os = "linux")]
fn linux_screen_off() -> bool {
    // простейшая проверка: XScreenSaver через `xset q` (если есть)
    if let Ok(out) = std::process::Command::new("xset").arg("q").output() {
        let text = String::from_utf8_lossy(&out.stdout);
        if text.contains("Monitor is Off") {
            return true;
        }
    }
    false
}

/// Пометить окно как рабочий стол (X11): тип DESKTOP и состояние BELOW.
#[cfg(target_os = "linux")]
fn set_desktop_window_hint(window: &Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Xlib(xlib) = handle.as_raw() else {
        return;
    };

    // окно (XID) берём из handle, соединение — своё
    let xlib_lib = match unsafe { x11_dl::xlib::Xlib::open() } {
        Ok(v) => v,
        Err(_) => return,
    };

    unsafe {
        let display = (xlib_lib.XOpenDisplay)(std::ptr::null());
        if display.is_null() {
            return;
        }

        let type_atom = (xlib_lib.XInternAtom)(display, c"_NET_WM_WINDOW_TYPE".as_ptr(), 0);
        let desktop = (xlib_lib.XInternAtom)(display, c"_NET_WM_WINDOW_TYPE_DESKTOP".as_ptr(), 0);
        let state_atom = (xlib_lib.XInternAtom)(display, c"_NET_WM_STATE".as_ptr(), 0);
        let below = (xlib_lib.XInternAtom)(display, c"_NET_WM_STATE_BELOW".as_ptr(), 0);

        let xa_atom = 4; // XA_ATOM

        (xlib_lib.XChangeProperty)(
            display,
            xlib.window as u64,
            type_atom,
            xa_atom,
            32,
            0,
            &desktop as *const _ as *const u8,
            1,
        );
        (xlib_lib.XChangeProperty)(
            display,
            xlib.window as u64,
            state_atom,
            xa_atom,
            32,
            0,
            &below as *const _ as *const u8,
            1,
        );

        (xlib_lib.XFlush)(display);
        (xlib_lib.XCloseDisplay)(display);
    }
}

/// Передаёт `HasDisplayHandle` в wgpu.
struct DisplayHolder<W>(W);

impl<W> std::fmt::Debug for DisplayHolder<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DisplayHolder")
    }
}

impl<W: winit::raw_window_handle::HasDisplayHandle> wallgen_core::raw_window_handle::HasDisplayHandle
    for DisplayHolder<W>
{
    fn display_handle(
        &self,
    ) -> std::result::Result<
        wallgen_core::raw_window_handle::DisplayHandle<'_>,
        wallgen_core::raw_window_handle::HandleError,
    > {
        self.0.display_handle()
    }
}

#[allow(dead_code)]
fn _keep(_: PathBuf) {}

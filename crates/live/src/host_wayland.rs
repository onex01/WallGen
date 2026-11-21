//! Хост Wayland: слой обоев через `zwlr_layer_shell_v1`.
//!
//! Работает на композиторах, реализующих wlr-layer-shell: KDE Plasma,
//! Sway, Hyprland, river, labwc, Wayfire.
//!
//! GNOME (Mutter) этот протокол не реализует — живые обои там невозможны,
//! об этом честно сообщаем и предлагаем X11-сессию.

use std::ffi::c_void;
use std::ptr::NonNull;

use anyhow::{Context, Result};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_output, wl_surface},
    Connection, Proxy, QueueHandle,
};

use wallgen_core::raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};

use crate::power::HostState;
use crate::{LiveConfig, LiveRuntime};

/// Есть ли на этом композиторе layer-shell.
pub fn available() -> bool {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return false;
    }
    let Ok(conn) = Connection::connect_to_env() else {
        return false;
    };
    let Ok((globals, _queue)) = registry_queue_init::<Probe>(&conn) else {
        return false;
    };
    globals
        .contents()
        .with_list(|list| list.iter().any(|g| g.interface == "zwlr_layer_shell_v1"))
}

/// Минимальное состояние только для перечисления глобальных объектов.
struct Probe;

impl ProvidesRegistryState for Probe {
    fn registry(&mut self) -> &mut RegistryState {
        unreachable!()
    }
    registry_handlers![];
}

delegate_registry!(Probe);

pub fn run(config: LiveConfig) -> Result<()> {
    let conn = Connection::connect_to_env().context("нет соединения с Wayland")?;
    let (globals, mut event_queue) = registry_queue_init::<WaylandApp>(&conn)?;
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh)
        .context("композитор не даёт wl_compositor")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context(
        "композитор не поддерживает wlr-layer-shell.\n\
         GNOME не умеет живые обои: войдите в сессию X11 или используйте KDE Plasma, Sway, Hyprland",
    )?;
    let output_state = OutputState::new(&globals, &qh);

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(
        &qh,
        surface,
        Layer::Background,
        Some("wallgen"),
        None,
    );
    // на весь экран, под всеми окнами, без клавиатуры и без резервирования места
    layer.set_anchor(Anchor::all());
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.set_size(0, 0);
    layer.commit();

    let mut app = WaylandApp {
        runtime: Some(LiveRuntime::new(config.recipe, config.fps_override)?),
        recipe_path: config.recipe_path.clone(),
        registry: RegistryState::new(&globals),
        output_state,
        layer: Some(layer),
        configured: false,
        size: (0, 0),
        scale: 1,
        state: HostState::default(),
        output: None,
        debug_frame: config.output.clone(),
        quiet: config.quiet,
        exit: false,
    };

    if let Some(rt) = app.runtime.as_mut() {
        rt.watch_recipe(app.recipe_path.clone());
    }

    // отладочный режим: сохранить кадр и выйти
    if let Some(path) = app.debug_frame.clone() {
        if let Some(rt) = app.runtime.as_mut() {
            rt.save_frame(&path)?;
        }
        return Ok(());
    }

    if !app.quiet {
        println!("живые обои Wayland (layer-shell) запущены");
    }

    app.run_loop(&conn, &mut event_queue)?;
    Ok(())
}

struct WaylandApp {
    runtime: Option<LiveRuntime>,
    recipe_path: Option<std::path::PathBuf>,
    registry: RegistryState,
    output_state: OutputState,
    layer: Option<LayerSurface>,
    configured: bool,
    /// Логический размер поверхности (без учёта масштаба).
    size: (u32, u32),
    scale: i32,
    state: HostState,
    output: Option<wl_output::WlOutput>,
    debug_frame: Option<std::path::PathBuf>,
    quiet: bool,
    exit: bool,
}

impl WaylandApp {
    fn run_loop(
        &mut self,
        conn: &Connection,
        event_queue: &mut wayland_client::EventQueue<Self>,
    ) -> Result<()> {
        use std::os::fd::{AsFd, AsRawFd};

        let fd = conn.as_fd().as_raw_fd();
        loop {
            // ждём события с небольшим таймаутом, чтобы успевать рисовать кадры
            let timeout_ms: i32 = if self.state.screen_off || self.state.hidden {
                250
            } else {
                4
            };
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
            if rc > 0 && (pfd.revents & libc::POLLIN) != 0 {
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
            }
            event_queue
                .dispatch_pending(self)
                .context("ошибка обработки событий Wayland")?;

            if self.exit {
                break;
            }

            self.tick();
        }
        Ok(())
    }

    fn tick(&mut self) {
        self.update_power();
        let state = self.state;
        let Some(rt) = self.runtime.as_mut() else {
            return;
        };
        rt.reload_if_changed();
        rt.poll_audio();

        if !state.screen_off && rt.wants_frame(&state) {
            rt.tick_time();
            if let Err(e) = rt.draw_surface() {
                eprintln!("кадр: {e}");
            }
        }
    }

    fn update_power(&mut self) {
        let mut s = HostState::default();
        s.on_battery = crate::power::on_battery();
        s.powersave = s.on_battery;
        self.state = s;
    }

    fn create_surface(&mut self, conn: &Connection, width: u32, height: u32) -> Result<()> {
        let layer = self.layer.as_ref().context("нет layer surface")?;
        let Some(rt) = self.runtime.as_mut() else {
            return Ok(());
        };

        let physical_w = width.saturating_mul(self.scale.max(1) as u32).max(16);
        let physical_h = height.saturating_mul(self.scale.max(1) as u32).max(16);

        let display_ptr = conn.backend().display_ptr() as *mut c_void;
        let surface_ptr = layer.wl_surface().id().as_ptr() as *mut c_void;

        let raw_display = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(
            NonNull::new(display_ptr).context("нулевой wl_display")?,
        ));
        let raw_window = RawWindowHandle::Wayland(WaylandWindowHandle::new(
            NonNull::new(surface_ptr).context("нулевой wl_surface")?,
        ));

        let gpu = wallgen_core::Gpu::new_with_display(raw_display)?;
        let renderer = wallgen_core::Renderer::new(gpu, physical_w, physical_h)?;

        let surface = unsafe {
            renderer
                .gpu
                .instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: Some(raw_display),
                    raw_window_handle: raw_window,
                })
        }
        .context("не удалось создать Vulkan-поверхность Wayland")?;
        let surface: wgpu::Surface<'static> = unsafe { std::mem::transmute(surface) };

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
            width: physical_w,
            height: physical_h,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&renderer.gpu.device, &config);

        rt.renderer = Some(renderer);
        rt.surface = Some(surface);
        rt.config = Some(config);
        rt.recipe.output.width = physical_w;
        rt.recipe.output.height = physical_h;
        rt.start_audio();
        Ok(())
    }

    fn resize(&mut self, width: u32, height: u32) {
        if self.size == (width, height) && self.configured {
            return;
        }
        self.size = (width, height);
        let physical_w = width.saturating_mul(self.scale.max(1) as u32).max(16);
        let physical_h = height.saturating_mul(self.scale.max(1) as u32).max(16);

        let Some(rt) = self.runtime.as_mut() else {
            return;
        };
        let Some(surface) = rt.surface.as_ref() else {
            return;
        };
        let Some(renderer) = rt.renderer.as_ref() else {
            return;
        };
        let mut config = rt.config.clone().unwrap_or(wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            width: physical_w,
            height: physical_h,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        });
        config.width = physical_w;
        config.height = physical_h;
        surface.configure(&renderer.gpu.device, &config);
        rt.config = Some(config);
        rt.recipe.output.width = physical_w;
        rt.recipe.output.height = physical_h;
    }
}

impl LayerShellHandler for WaylandApp {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        let (w, h) = configure.new_size;
        let (w, h) = if w == 0 || h == 0 {
            // композитор не задал размер — берём весь экран
            crate::power::primary_screen_size().unwrap_or((1920, 1080))
        } else {
            (w, h)
        };

        if !self.configured {
            self.configured = true;
            self.size = (w, h);
            if let Err(e) = self.create_surface(conn, w, h) {
                eprintln!("не удалось создать поверхность: {e}");
                self.exit = true;
            }
        } else {
            self.resize(w, h);
        }
    }
}

impl CompositorHandler for WaylandApp {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        if new_factor != self.scale {
            self.scale = new_factor;
            if let Some(layer) = &self.layer {
                let _ = layer.set_buffer_scale(new_factor.max(1) as u32);
            }
            if self.configured {
                let (w, h) = self.size;
                self.resize(w, h);
            }
        }
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        output: &wl_output::WlOutput,
    ) {
        self.output = Some(output.clone());
        if let Some(info) = self.output_state.info(output) {
            let scale = info.scale_factor.max(1);
            if scale != self.scale {
                self.scale = scale;
                if let Some(layer) = &self.layer {
                    let _ = layer.set_buffer_scale(scale as u32);
                }
            }
        }
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
        self.output = None;
    }
}

impl OutputHandler for WaylandApp {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
}

impl ProvidesRegistryState for WaylandApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

delegate_registry!(WaylandApp);
delegate_compositor!(WaylandApp);
delegate_output!(WaylandApp);
delegate_layer!(WaylandApp);

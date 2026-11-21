//! Хост Windows: окно-обои за иконками рабочего стола.
//!
//! Приём: находим окно `WorkerW` — родителя `SHELLDLL_DefView`
//! (в Windows 10/11 после `SHELLDLL_DefView` идёт пустой `WorkerW`),
//! и делаем наше окно его дочерним. Окно Explorer пересоздаётся при
//! перезапуске — поэтому хост периодически проверяет родителя и
//! переустанавливается.

use anyhow::{Context, Result};
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, TRUE};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, EnumWindows, FindWindowExW, FindWindowW, GetParent,
    IsWindow, RegisterClassW, SetParent, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW,
    HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOW, WINDOW_EX_STYLE, WNDCLASSW,
    WS_CHILD, WS_VISIBLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use crate::power::HostState;
use crate::{LiveConfig, LiveRuntime};

pub fn run(config: LiveConfig) -> Result<()> {
    // без этого окно на масштабировании 125–150% меньше рабочего стола
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let mut runtime = LiveRuntime::new(config.recipe, config.fps_override)?;
    runtime.watch_recipe(config.recipe_path.clone());

    // отладочный режим: сохранить кадр и выйти
    if let Some(path) = config.output {
        runtime.save_frame(&path)?;
        return Ok(());
    }

    if !config.quiet {
        println!("ищу окно рабочего стола (WorkerW)…");
    }
    let parent = find_desktop_worker()
        .context("не найдено окно WorkerW. Нужны Windows 10/11 и запущенный Explorer")?;
    if !config.quiet {
        println!("родитель найден");
    }

    let mut host = DesktopHost::new(runtime, parent)?;
    host.run_loop();
    Ok(())
}

struct DesktopHost {
    runtime: LiveRuntime,
    hwnd: HWND,
    parent: HWND,
    state: HostState,
}

impl DesktopHost {
    fn new(mut runtime: LiveRuntime, parent: HWND) -> Result<Self> {
        let (w, h) = desktop_size().unwrap_or((1920, 1080));
        println!("окно обоев: {w}x{h}");

        runtime.recipe.output.width = w;
        runtime.recipe.output.height = h;

        unsafe {
            let hwnd = create_child_window(parent, w, h)?;
            let _ = SetParent(hwnd, Some(parent));
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_BOTTOM),
                0,
                0,
                w as i32,
                h as i32,
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = ShowWindow(parent, SW_SHOW);

            // GPU-контекст создаём один раз — из него же берём surface.
            // Windows требует display handle даже для Win32-окна: без него
            // wgpu 30 возвращает CreateSurfaceError::MissingDisplayHandle.
            let gpu = create_gpu()?;
            let instance = gpu.instance.clone();
            let renderer = wallgen_core::Renderer::new(gpu, w, h)?;

            let surface = instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: None,
                raw_window_handle: wallgen_core::raw_window_handle::RawWindowHandle::Win32(
                    wallgen_core::raw_window_handle::Win32WindowHandle::new(
                        std::num::NonZeroIsize::new(hwnd.0 as isize)
                            .context("нулевой HWND")?,
                    ),
                ),
            })?;
            let surface: wgpu::Surface<'static> = std::mem::transmute(surface);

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

            Ok(Self {
                runtime,
                hwnd,
                parent,
                state: HostState::default(),
            })
        }
    }

    fn run_loop(&mut self) {
        println!("живые обои запущены. Ctrl+C для выхода.");
        let mut last_check = std::time::Instant::now();

        loop {
            // Explorer мог перезапуститься — переустанавливаем окно
            if last_check.elapsed().as_secs() >= 5 {
                last_check = std::time::Instant::now();
                if !unsafe { IsWindow(Some(self.parent)).as_bool() } {
                    println!("рабочий стол пересоздан — ищу WorkerW заново");
                    if let Some(new_parent) = find_desktop_worker() {
                        self.parent = new_parent;
                        unsafe {
                            let _ = SetParent(self.hwnd, Some(new_parent));
                            let _ = SetWindowPos(
                                self.hwnd,
                                Some(HWND_BOTTOM),
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                        }
                        println!("переустановлено");
                    }
                }
            }

            self.runtime.reload_if_changed();
            self.runtime.poll_audio();
            self.update_power();

            if !self.state.screen_off && self.runtime.wants_frame(&self.state) {
                self.runtime.tick_time();
                if let Err(e) = self.runtime.draw_surface() {
                    eprintln!("кадр: {e}");
                }
            }

            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    fn update_power(&mut self) {
        let mut s = HostState::default();
        s.on_battery = crate::power::on_battery();
        if s.on_battery {
            s.powersave = true;
        }

        let silence_secs = self
            .runtime
            .recipe
            .power
            .rules
            .iter()
            .find(|r| matches!(r.when, wallgen_core::recipe::PowerCondition::Silence))
            .map(|r| r.secs)
            .unwrap_or(0.0);
        if silence_secs > 0.0 && self.runtime.audio_state.silence > 0.5 {
            s.powersave = true;
        }

        self.state = s;
    }
}

// ---------------------------------------------------------------- Win32

fn desktop_size() -> Option<(u32, u32)> {
    unsafe {
        let monitor = MonitorFromWindow(HWND(std::ptr::null_mut()), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let r = info.rcMonitor;
            Some(((r.right - r.left) as u32, (r.bottom - r.top) as u32))
        } else {
            None
        }
    }
}

/// Найти окно `WorkerW`, в котором рисуются обои.
fn find_desktop_worker() -> Option<HWND> {
    unsafe {
        // 1) классический путь: Progman -> SHELLDLL_DefView -> следующий WorkerW
        if let Ok(progman) = FindWindowW(windows::core::w!("Progman"), PCWSTR::null()) {
            if let Ok(_def_view) = FindWindowExW(
                Some(progman),
                None,
                windows::core::w!("SHELLDLL_DefView"),
                PCWSTR::null(),
            ) {
                if let Ok(worker) = FindWindowExW(
                    None,
                    Some(progman),
                    windows::core::w!("WorkerW"),
                    PCWSTR::null(),
                ) {
                    if !worker.is_invalid() {
                        return Some(worker);
                    }
                }
                return Some(progman);
            }
        }

        // 2) перебор: у WorkerW есть дочерний SHELLDLL_DefView
        unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let out = lparam.0 as *mut Option<HWND>;
            unsafe {
                if let Ok(child) = FindWindowExW(
                    Some(hwnd),
                    None,
                    windows::core::w!("SHELLDLL_DefView"),
                    PCWSTR::null(),
                ) {
                    if !child.is_invalid() {
                        if let Ok(parent) = GetParent(child) {
                            if !parent.is_invalid() && parent != hwnd {
                                *out = Some(parent);
                                return BOOL(0);
                            }
                        }
                        *out = Some(hwnd);
                        return BOOL(0);
                    }
                }
            }
            TRUE
        }

        let mut result: Option<HWND> = None;
        let _ = EnumWindows(
            Some(callback),
            LPARAM(&mut result as *mut Option<HWND> as isize),
        );
        result
    }
}

fn create_child_window(parent: HWND, w: u32, h: u32) -> Result<HWND> {
    static REGISTERED: std::sync::Once = std::sync::Once::new();
    REGISTERED.call_once(|| unsafe {
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;

        let mut wc = WNDCLASSW::default();
        wc.lpfnWndProc = Some(def_window_proc);
        wc.hInstance = GetModuleHandleW(None).unwrap_or_default().into();
        wc.lpszClassName = windows::core::w!("WallgenDesktopBase");
        wc.style = CS_HREDRAW | CS_VREDRAW;
        let _ = RegisterClassW(&wc);
    });

    unsafe {
        let hwnd = CreateWindowExW(
            // не активируется и не попадает в Alt+Tab
            WINDOW_EX_STYLE(WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0),
            windows::core::w!("WallgenDesktopBase"),
            windows::core::w!("wallgen live"),
            // WS_CHILD и WS_POPUP взаимоисключающие — оставляем только CHILD
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            w as i32,
            h as i32,
            Some(parent),
            None,
            None,
            None,
        )?;
        Ok(hwnd)
    }
}

unsafe extern "system" fn def_window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn create_gpu() -> Result<wallgen_core::Gpu> {
    // Ключевое исправление: instance создаётся с display handle.
    // wgpu 30 без него не даёт создать surface для Win32-окна.
    let display = wallgen_core::raw_window_handle::RawDisplayHandle::Windows(
        wallgen_core::raw_window_handle::WindowsDisplayHandle::new(),
    );
    wallgen_core::Gpu::new_with_display(display)
}

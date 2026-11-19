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
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, EnumWindows, FindWindowExW, FindWindowW, GetParent,
    IsWindow, RegisterClassW, SetParent, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW,
    HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOW, WINDOW_EX_STYLE, WNDCLASSW,
    WS_CHILD, WS_POPUP, WS_VISIBLE,
};

use crate::power::HostState;
use crate::{LiveConfig, LiveRuntime};

pub fn run(config: LiveConfig) -> Result<()> {
    let mut runtime = LiveRuntime::new(config.recipe, config.fps_override)?;

    // отладочный режим: сохранить кадр и выйти
    if let Some(path) = config.output {
        runtime.save_frame(&path)?;
        return Ok(());
    }

    println!("ищу окно рабочего стола (WorkerW)…");
    let parent = find_desktop_worker()
        .context("не найдено окно WorkerW. Нужны Windows 10/11 и запущенный Explorer")?;
    println!("родитель найден");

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

            // GPU-контекст создаём один раз — из него же берём surface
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
        s.on_battery = windows_on_battery();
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

fn windows_on_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    unsafe {
        let mut status = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut status).is_ok() {
            status.ACLineStatus == 0 // 0 — на батарее
        } else {
            false
        }
    }
}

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
            WINDOW_EX_STYLE(0),
            windows::core::w!("WallgenDesktopBase"),
            windows::core::w!("wallgen-live"),
            WS_CHILD | WS_VISIBLE | WS_POPUP,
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
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        ..Default::default()
    }))
    .map_err(|e| anyhow::anyhow!("нет GPU-адаптера: {e}"))?;

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("wallgen-live"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        memory_hints: wgpu::MemoryHints::Performance,
        trace: wgpu::Trace::Off,
    }))?;

    Ok(wallgen_core::Gpu {
        info: adapter.get_info(),
        instance,
        adapter,
        device,
        queue,
    })
}

//! Хост Windows: окно-обои за иконками рабочего стола.
//!
//! Приём: находим окно `WorkerW` — родителя `SHELLDLL_DefView`
//! (в Windows 10/11 после `SHELLDLL_DefView` идёт пустой `WorkerW`),
//! и делаем наше окно его дочерним. Окно Explorer пересоздаётся при
//! перезапуске — поэтому хост периодически проверяет родителя и
//! переустанавливается.

use anyhow::Result;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, TRUE};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetWindowRect, SetParent, SetWindowPos, ShowWindow,
    HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOW, WS_CHILD, WS_VISIBLE,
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
    let Some(parent) = find_desktop_worker() else {
        anyhow::bail!(
            "не найдено окно WorkerW. Убедитесь, что запущен Explorer и Windows 10/11"
        );
    };
    println!("родитель найден: {parent:?}");

    let mut host = DesktopHost::new(runtime, parent)?;
    host.run_loop();
    Ok(())
}

/// Создать окно и встроить его в обои, дальше — цикл отрисовки.
struct DesktopHost {
    runtime: LiveRuntime,
    hwnd: HWND,
    parent: HWND,
    state: HostState,
}

impl DesktopHost {
    fn new(runtime: LiveRuntime, parent: HWND) -> Result<Self> {
        let (x, y, w, h) = desktop_rect().unwrap_or((0, 0, 1920, 1080));

        println!("окно обоев: {w}x{h} в ({x},{y})");
        let mut runtime = runtime;
        runtime.recipe.output.width = w;
        runtime.recipe.output.height = h;

        unsafe {
            // дочернее окно в WorkerW: координаты — в системе родителя
            let hwnd = create_child_window(parent, w, h)?;
            SetParent(hwnd, Some(parent)).ok()?;
            let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, w as i32, h as i32, SWP_NOACTIVATE);
            let _ = ShowWindow(hwnd, SW_SHOW);

            // гарантируем, что родитель видим
            let _ = ShowWindow(parent, SW_SHOW);

            let gpu = create_gpu(hwnd)?;
            let mut renderer = wallgen_core::Renderer::new(gpu, w, h)?;

            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                display: Some(Box::new(WindowHandleHolder(hwnd))),
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let surface = instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(
                    wallgen_core::raw_window_handle::RawDisplayHandle::Windows(
                        wallgen_core::raw_window_handle::WindowsDisplayHandle::new(),
                    ),
                ),
                raw_window_handle: wallgen_core::raw_window_handle::RawWindowHandle::Win32(
                    wallgen_core::raw_window_handle::Win32WindowHandle::new(
                        std::num::NonZeroIsize::new(hwnd.0 as isize).unwrap(),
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
        let mut last_parent_check = std::time::Instant::now();

        loop {
            // если Explorer перезапустился — родитель невалиден
            if last_parent_check.elapsed().as_secs() >= 5 {
                last_parent_check = std::time::Instant::now();
                if !is_window_valid(self.parent) {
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
                        println!("переустановлено в {new_parent:?}");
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

            // отдаём время системе, но не спим слишком долго
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    fn update_power(&mut self) {
        let mut s = HostState::default();
        s.on_battery = windows_on_battery();
        s.screen_off = windows_screen_off();
        if s.on_battery {
            s.powersave = true;
        }

        let silence_secs = self
            .runtime
            .recipe
            .power
            .rules
            .iter()
            .find(|r| {
                matches!(
                    r.when,
                    wallgen_core::recipe::PowerCondition::Silence
                )
            })
            .map(|r| r.secs)
            .unwrap_or(0.0);
        if silence_secs > 0.0 && self.runtime.audio_state.silence > 0.5 {
            s.powersave = true;
        }

        self.state = s;
    }
}

// ---------------------------------------------------------------- Win32

fn is_window_valid(hwnd: HWND) -> bool {
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(hwnd)).as_bool() }
}

fn windows_on_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    unsafe {
        let mut status = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut status).is_ok() {
            // 0 — на батарее, 1 — в сети, 255 — неизвестно
            status.ACLineStatus == 0
        } else {
            false
        }
    }
}

fn windows_screen_off() -> bool {
    // monitor off не отслеживаем без хуков — возвращаем false
    false
}

fn desktop_rect() -> Option<(i32, i32, u32, u32)> {
    unsafe {
        let monitor = MonitorFromWindow(None, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let r = info.rcMonitor;
            Some((r.left, r.top, (r.right - r.left) as u32, (r.bottom - r.top) as u32))
        } else {
            None
        }
    }
}

/// Найти окно `WorkerW`, которое рисует обои (родитель `SHELLDLL_DefView`).
fn find_desktop_worker() -> Option<HWND> {
    unsafe {
        // 1) Progman с SHELLDLL_DefView
        let progman = FindWindowW(windows::core::w!("Progman"), None).ok()?;
        let def_view = FindWindowExW(Some(progman), None, windows::core::w!("SHELLDLL_DefView"), None)
            .ok();

        if let Some(dv) = def_view {
            // 2) у его родителя часто есть соседний WorkerW — в нём и живут обои
            if let Ok(worker) = FindWindowExW(None, Some(progman), windows::core::w!("WorkerW"), None) {
                if !worker.is_invalid() {
                    return Some(worker);
                }
            }
            // или сам Progman
            return Some(progman);
        }

        // 3) иначе перебираем все WorkerW и ищем тот, у которого есть DefView
        let mut found: Option<HWND> = None;
        unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let out = lparam.0 as *mut Option<HWND>;
            if let Ok(child) =
                FindWindowExW(Some(hwnd), None, windows::core::w!("SHELLDLL_DefView"), None)
            {
                if !child.is_invalid() {
                    // родитель DefView = WorkerW с обоями
                    if let Ok(parent) =
                        windows::Win32::UI::WindowsAndMessaging::GetParent(child)
                    {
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
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, WINDOW_EX_STYLE, WS_POPUP,
    };

    static CLASS_REGISTERED: std::sync::Once = std::sync::Once::new();
    CLASS_REGISTERED.call_once(|| unsafe {
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            RegisterClassW, WNDCLASSW, CS_HREDRAW, CS_VREDRAW,
        };

        let class_name = windows::core::w!("WallgenDesktopBase");
        let mut wc = WNDCLASSW::default();
        wc.lpfnWndProc = Some(def_window_proc);
        wc.hInstance = GetModuleHandleW(None).unwrap_or_default();
        wc.lpszClassName = class_name;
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
    unsafe { windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn create_gpu(hwnd: HWND) -> Result<wallgen_core::Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let _ = hwnd;
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        ..Default::default()
    }))
    .ok_or_else(|| anyhow::anyhow!("нет GPU-адаптера"))?;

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

struct WindowHandleHolder(HWND);

impl wallgen_core::raw_window_handle::HasDisplayHandle for WindowHandleHolder {
    fn display_handle(
        &self,
    ) -> std::result::Result<
        wallgen_core::raw_window_handle::DisplayHandle<'_>,
        wallgen_core::raw_window_handle::HandleError,
    > {
        Ok(unsafe {
            wallgen_core::raw_window_handle::DisplayHandle::borrow_raw(
                wallgen_core::raw_window_handle::RawDisplayHandle::Windows(
                    wallgen_core::raw_window_handle::WindowsDisplayHandle::new(),
                ),
            )
        })
    }
}

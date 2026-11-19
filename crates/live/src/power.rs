//! Состояние системы для правил энергосбережения.

#[derive(Debug, Clone, Copy, Default)]
pub struct HostState {
    /// Другое окно развёрнуто на весь экран.
    pub fullscreen: bool,
    /// Питание от батареи.
    pub on_battery: bool,
    /// Экран выключен (DPMS) или сессия заблокирована.
    pub screen_off: bool,
    /// Окно обоев скрыто/перекрыто.
    pub hidden: bool,
    /// Сработало правило «энергосбережение».
    pub powersave: bool,
}

#[allow(dead_code)]
pub fn primary_screen_size() -> Option<(u32, u32)> {
    screen_impl::screen_size()
}

#[cfg(target_os = "linux")]
mod screen_impl {
    use std::process::Command;

    pub fn screen_size() -> Option<(u32, u32)> {
        // X11: xrandr
        if let Ok(out) = Command::new("xrandr").arg("--current").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if line.contains('*') {
                    let mut it = line.split_whitespace();
                    if let Some(res) = it.next() {
                        if let Some((w, h)) = parse(res) {
                            return Some((w, h));
                        }
                    }
                }
            }
        }
        None
    }

    fn parse(s: &str) -> Option<(u32, u32)> {
        let (w, h) = s.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    }
}

#[cfg(windows)]
mod screen_impl {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    pub fn screen_size() -> Option<(u32, u32)> {
        unsafe {
            let w = GetSystemMetrics(SM_CXSCREEN);
            let h = GetSystemMetrics(SM_CYSCREEN);
            if w > 0 && h > 0 {
                Some((w as u32, h as u32))
            } else {
                None
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod screen_impl {
    pub fn screen_size() -> Option<(u32, u32)> {
        None
    }
}

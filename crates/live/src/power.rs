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

/// Размер основного экрана.
pub fn primary_screen_size() -> Option<(u32, u32)> {
    screen_impl::screen_size()
}

/// Работаем ли от батареи.
pub fn on_battery() -> bool {
    power_impl::on_battery()
}

/// Выключен ли экран.
pub fn screen_off() -> bool {
    power_impl::screen_off()
}

// ---------------------------------------------------------------- Linux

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

#[cfg(target_os = "linux")]
mod power_impl {
    pub fn on_battery() -> bool {
        // /sys/class/power_supply/*/type == Battery && адаптер не в сети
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
        for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
            let path = e.path();
            let read = |name: &str| std::fs::read_to_string(path.join(name)).unwrap_or_default();
            if read("type").trim() == "Mains" && read("online").trim() == "1" {
                return false;
            }
        }
        true
    }

    pub fn screen_off() -> bool {
        // простейшая проверка: XScreenSaver через `xset q` (если есть)
        if let Ok(out) = std::process::Command::new("xset").arg("q").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            if text.contains("Monitor is Off") {
                return true;
            }
        }
        false
    }
}

// ---------------------------------------------------------------- Windows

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

#[cfg(windows)]
mod power_impl {
    pub fn on_battery() -> bool {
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

    pub fn screen_off() -> bool {
        false
    }
}

// ---------------------------------------------------------------- прочее

#[cfg(not(any(target_os = "linux", windows)))]
mod screen_impl {
    pub fn screen_size() -> Option<(u32, u32)> {
        None
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod power_impl {
    pub fn on_battery() -> bool {
        false
    }
    pub fn screen_off() -> bool {
        false
    }
}

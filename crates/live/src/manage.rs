//! Управление фоновым процессом обоев: PID-файл, запуск, остановка, автозапуск.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

/// Каталог настроек приложения.
///
/// Linux/macOS: `$XDG_CONFIG_HOME/wallgen` или `~/.config/wallgen`.
/// Windows: `%APPDATA%\wallgen`.
pub fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("WALLGEN_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(dir).join("wallgen");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config/wallgen");
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("wallgen");
    }
    PathBuf::from("wallgen-config")
}

/// Убедиться, что каталог настроек существует.
pub fn ensure_config_dir() -> Result<PathBuf> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("не удалось создать {}", dir.display()))?;
    Ok(dir)
}

pub fn recipe_path() -> PathBuf {
    config_dir().join("live.toml")
}

pub fn pid_path() -> PathBuf {
    config_dir().join("live.pid")
}

pub fn log_path() -> PathBuf {
    config_dir().join("live.log")
}

/// Записать PID текущего процесса.
pub fn write_pid() -> Result<()> {
    ensure_config_dir()?;
    std::fs::write(pid_path(), std::process::id().to_string())
        .context("не удалось записать PID-файл")
}

/// Удалить PID-файл, если он наш.
pub fn remove_pid() {
    let path = pid_path();
    if let Ok(text) = std::fs::read_to_string(&path) {
        if text.trim() == std::process::id().to_string() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// PID запущенных обоев, если процесс жив.
pub fn running_pid() -> Option<u32> {
    let text = std::fs::read_to_string(pid_path()).ok()?;
    let pid: u32 = text.trim().parse().ok()?;
    if pid_alive(pid) { Some(pid) } else { None }
}

/// Остановить запущенные обои по PID-файлу.
pub fn stop() -> Result<bool> {
    let Some(pid) = running_pid() else {
        let _ = std::fs::remove_file(pid_path());
        return Ok(false);
    };
    kill(pid)?;
    // ждём завершения до 3 секунд
    for _ in 0..30 {
        if !pid_alive(pid) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = std::fs::remove_file(pid_path());
    Ok(true)
}

/// Запустить обои отдельным процессом и вернуть его PID.
///
/// Вывод направляется в `live.log`, поэтому родитель может сразу выйти.
pub fn spawn_background(recipe: Option<&Path>) -> Result<u32> {
    let exe = std::env::current_exe().context("не удалось найти исполняемый файл")?;
    let dir = ensure_config_dir()?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("live.log"))
        .context("не удалось открыть live.log")?;
    let log_err = log.try_clone().context("не удалось продублировать лог")?;

    let mut cmd = Command::new(exe);
    cmd.arg("live").arg("--foreground").arg("--quiet");
    if let Some(path) = recipe {
        cmd.arg("--recipe").arg(path);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                // новая сессия: обои переживут закрытие терминала
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // отдельная группа процессов и без окна консоли
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }

    let child = cmd.spawn().context("не удалось запустить обои")?;
    let pid = child.id();
    // родитель не ждёт ребёнка
    std::mem::forget(child);
    Ok(pid)
}

// ---------------------------------------------------------------- автозапуск

/// Состояние автозапуска.
#[derive(Debug, Clone)]
pub struct AutostartStatus {
    pub enabled: bool,
    /// Как именно реализован автозапуск (для сообщения пользователю).
    pub mechanism: String,
    /// Путь к файлу/ключу, если применимо.
    pub location: Option<String>,
}

#[cfg(target_os = "linux")]
fn systemd_user_available() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-system-running"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| {
            // running/degraded/starting — система жива
            s.success() || matches!(s.code(), Some(1))
        })
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn unit_path() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(dir).join("systemd/user/wallgen-live.service");
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/systemd/user/wallgen-live.service")
}

#[cfg(target_os = "linux")]
fn desktop_path() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(dir).join("autostart/wallgen-live.desktop");
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/autostart/wallgen-live.desktop")
}

/// Включить автозапуск.
///
/// Linux: systemd user unit (если systemd работает), иначе XDG `.desktop`.
/// Windows: `HKCU\...\Run`.
pub fn autostart_enable() -> Result<AutostartStatus> {
    let exe = std::env::current_exe().context("не удалось найти исполняемый файл")?;

    #[cfg(target_os = "linux")]
    {
        if systemd_user_available() {
            let path = unit_path();
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let unit = format!(
                "[Unit]\n\
                 Description=wallgen live wallpaper\n\
                 After=graphical-session.target\n\
                 PartOf=graphical-session.target\n\
                 \n\
                 [Service]\n\
                 Type=simple\n\
                 ExecStart=\"{}\" live --foreground\n\
                 Restart=on-failure\n\
                 RestartSec=3\n\
                 \n\
                 [Install]\n\
                 WantedBy=graphical-session.target\n",
                exe.display()
            );
            std::fs::write(&path, unit)
                .with_context(|| format!("не удалось записать {}", path.display()))?;
            let _ = Command::new("systemctl")
                .args(["--user", "daemon-reload"])
                .status();
            let status = Command::new("systemctl")
                .args(["--user", "enable", "wallgen-live.service"])
                .status()
                .context("не удалось вызвать systemctl")?;
            if !status.success() {
                bail!("systemctl не смог включить wallgen-live.service");
            }
            return Ok(AutostartStatus {
                enabled: true,
                mechanism: "systemd (user)".into(),
                location: Some(path.display().to_string()),
            });
        }

        let path = desktop_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let entry = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=wallgen live wallpaper\n\
             Exec=\"{}\" live --foreground\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(&path, entry)
            .with_context(|| format!("не удалось записать {}", path.display()))?;
        return Ok(AutostartStatus {
            enabled: true,
            mechanism: "XDG autostart".into(),
            location: Some(path.display().to_string()),
        });
    }

    #[cfg(windows)]
    {
        let value = format!("\"{}\" live --foreground", exe.display());
        let status = Command::new("reg")
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "WallGenLive",
                "/t",
                "REG_SZ",
                "/d",
                &value,
                "/f",
            ])
            .status()
            .context("не удалось вызвать reg.exe")?;
        if !status.success() {
            bail!("не удалось записать ключ автозапуска");
        }
        return Ok(AutostartStatus {
            enabled: true,
            mechanism: "реестр Windows (HKCU\\...\\Run)".into(),
            location: Some("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\WallGenLive".into()),
        });
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = exe;
        bail!("автозапуск не поддержан на этой платформе")
    }
}

/// Выключить автозапуск.
pub fn autostart_disable() -> Result<AutostartStatus> {
    #[cfg(target_os = "linux")]
    {
        let unit = unit_path();
        let had_unit = unit.exists();
        if had_unit {
            let _ = Command::new("systemctl")
                .args(["--user", "disable", "wallgen-live.service"])
                .status();
            let _ = std::fs::remove_file(&unit);
            let _ = Command::new("systemctl")
                .args(["--user", "daemon-reload"])
                .status();
        }
        let desktop = desktop_path();
        let had_desktop = desktop.exists();
        if had_desktop {
            let _ = std::fs::remove_file(&desktop);
        }
        return Ok(AutostartStatus {
            enabled: false,
            mechanism: if had_unit {
                "systemd (user)".into()
            } else if had_desktop {
                "XDG autostart".into()
            } else {
                "не было включено".into()
            },
            location: None,
        });
    }

    #[cfg(windows)]
    {
        let status = Command::new("reg")
            .args([
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "WallGenLive",
                "/f",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .context("не удалось вызвать reg.exe")?;
        return Ok(AutostartStatus {
            enabled: false,
            mechanism: if status.success() {
                "реестр Windows (HKCU\\...\\Run)".into()
            } else {
                "не было включено".into()
            },
            location: None,
        });
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        bail!("автозапуск не поддержан на этой платформе")
    }
}

/// Текущее состояние автозапуска.
pub fn autostart_status() -> AutostartStatus {
    #[cfg(target_os = "linux")]
    {
        let unit = unit_path();
        if unit.exists() {
            return AutostartStatus {
                enabled: true,
                mechanism: "systemd (user)".into(),
                location: Some(unit.display().to_string()),
            };
        }
        let desktop = desktop_path();
        if desktop.exists() {
            return AutostartStatus {
                enabled: true,
                mechanism: "XDG autostart".into(),
                location: Some(desktop.display().to_string()),
            };
        }
        return AutostartStatus {
            enabled: false,
            mechanism: if systemd_user_available() {
                "systemd (user)".into()
            } else {
                "XDG autostart".into()
            },
            location: None,
        };
    }

    #[cfg(windows)]
    {
        let out = Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "WallGenLive",
            ])
            .output();
        let enabled = out.map(|o| o.status.success()).unwrap_or(false);
        return AutostartStatus {
            enabled,
            mechanism: "реестр Windows (HKCU\\...\\Run)".into(),
            location: enabled
                .then(|| "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\WallGenLive".into()),
        };
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        AutostartStatus {
            enabled: false,
            mechanism: "не поддержано".into(),
            location: None,
        }
    }
}

// ---------------------------------------------------------------- платформа

#[cfg(unix)]
fn pid_alive(pid: u32) -> bool {
    // kill(pid, 0) — проверка существования без отправки сигнала
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

#[cfg(unix)]
fn kill(pid: u32) -> Result<()> {
    let rc = unsafe { libc::kill(pid as i32, libc::SIGTERM) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() != Some(libc::ESRCH) {
            return Err(err).context("не удалось остановить обои");
        }
    }
    Ok(())
}

#[cfg(windows)]
fn pid_alive(pid: u32) -> bool {
    // tasklist /FI "PID eq N" печатает строку только если процесс жив
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .map(|o| {
            let text = String::from_utf8_lossy(&o.stdout);
            text.contains(&pid.to_string())
        })
        .unwrap_or(false)
}

#[cfg(windows)]
fn kill(pid: u32) -> Result<()> {
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("не удалось вызвать taskkill")?;
    if !status.success() {
        bail!("taskkill не смог остановить процесс {pid}");
    }
    Ok(())
}

#[allow(dead_code)]
fn _p(_: &Path) {}

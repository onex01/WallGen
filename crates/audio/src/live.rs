//! Живой захват системного вывода (loopback): звук любого плеера.
//!
//! - Linux: `parec` (PipeWire/PulseAudio) или `pw-record` — без сборочных зависимостей.
//! - Windows: WASAPI loopback.
//! - Android: `AudioPlaybackCapture` из Java-слоя через [`ExternalCapture`].
//! - Микрофон: опционально, через тот же `parec` с явным устройством.

use std::sync::{Arc, Mutex};

use crate::analyzer::{Analyzer, Spectrum};

pub use self::platform::Platform;

pub type AudioError = anyhow::Error;

/// Общий буфер: аудио-поток пишет, UI читает.
#[derive(Clone)]
pub struct SharedSpectrum(Arc<Mutex<Spectrum>>);

impl SharedSpectrum {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Spectrum::default())))
    }
    pub fn get(&self) -> Spectrum {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn set(&self, s: Spectrum) {
        if let Ok(mut g) = self.0.lock() {
            *g = s;
        }
    }
}

impl Default for SharedSpectrum {
    fn default() -> Self {
        Self::new()
    }
}

/// Что слушаем.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CaptureTarget {
    /// Системный вывод — звук любого приложения.
    System,
    /// Микрофон.
    Mic,
}

/// Внешний источник: семплы приходят извне (Android JNI, тесты).
pub struct ExternalCapture {
    pub spectrum: SharedSpectrum,
    analyzer: Arc<Mutex<Analyzer>>,
}

impl ExternalCapture {
    pub fn new(sample_rate: u32, attack: f32, release: f32) -> Self {
        let analyzer = Arc::new(Mutex::new(Analyzer::new(
            sample_rate, attack, release, true, 1.0,
        )));
        Self {
            spectrum: SharedSpectrum::new(),
            analyzer,
        }
    }

    /// Подать interleaved-семплы из аудио-колбэка Java/Kotlin.
    pub fn feed_interleaved(&self, data: &[f32], channels: usize) {
        let mut a = self.analyzer.lock().unwrap_or_else(|e| e.into_inner());
        a.push_interleaved(data, channels);
        self.spectrum.set(a.spectrum());
    }

    pub fn set_behaviour(&self, attack: f32, release: f32) {
        self.set_full_behaviour(attack, release, true, 1.0);
    }

    /// Полные настройки: сглаживание, автогромкость и усиление.
    pub fn set_full_behaviour(&self, attack: f32, release: f32, auto_gain: bool, gain: f32) {
        if let Ok(mut a) = self.analyzer.lock() {
            a.set_behaviour(attack, release, auto_gain, gain);
        }
    }
}

/// Живой захват. Держите объект живым, пока нужен звук.
pub struct LiveCapture {
    pub spectrum: SharedSpectrum,
    pub device_name: String,
    #[allow(dead_code)]
    inner: crate::platform::Platform,
}

impl LiveCapture {
    pub fn start(target: CaptureTarget, attack: f32, release: f32) -> anyhow::Result<Self> {
        platform::start(target, attack, release)
    }

    /// Список доступных устройств для UI.
    pub fn list_devices() -> Vec<String> {
        platform::list_devices()
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod platform {
    use super::*;
    use anyhow::{Context, Result, bail};
    use std::io::Read;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};

    pub struct Platform {
        child: Option<Child>,
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for Platform {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(mut c) = self.child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    fn have(bin: &str) -> bool {
        Command::new("sh")
            .arg("-c")
            .arg(format!("command -v {bin}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn spawn_parec(target: CaptureTarget) -> Result<(Child, String)> {
        let device = if target == CaptureTarget::System {
            "@DEFAULT_MONITOR@"
        } else {
            "@DEFAULT_SOURCE@"
        };
        let child = Command::new("parec")
            .args([
                "--format=s16le",
                "--rate=48000",
                "--channels=2",
                "--latency-msec=20",
                &format!("--device={device}"),
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("не удалось запустить parec")?;
        Ok((child, format!("parec ({device})")))
    }

    fn spawn_pw_record(target: CaptureTarget) -> Result<(Child, String)> {
        let device = if target == CaptureTarget::System {
            "@DEFAULT_MONITOR@"
        } else {
            "@DEFAULT_SOURCE@"
        };
        let child = Command::new("pw-record")
            .args([
                &format!("--target={device}"),
                "--rate=48000",
                "--channels=2",
                "--format=s16",
                "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("не удалось запустить pw-record")?;
        Ok((child, format!("pw-record ({device})")))
    }

    pub fn start(target: CaptureTarget, attack: f32, release: f32) -> Result<LiveCapture> {
        let (mut child, name) = if have("parec") {
            spawn_parec(target)?
        } else if have("pw-record") {
            spawn_pw_record(target)?
        } else {
            bail!(
                "не найден parec или pw-record. Установите pulseaudio-utils или pipewire-tools; \
                 для тестов можно использовать audio.source = \"file\""
            );
        };

        let mut stdout = child.stdout.take().context("нет stdout у аудио-процесса")?;
        let spectrum = SharedSpectrum::new();
        let shared = spectrum.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();

        let thread = std::thread::spawn(move || {
            let mut analyzer = Analyzer::new(48000, attack, release, true, 1.0);
            let mut raw = vec![0u8; 48000 / 50 * 2 * 2]; // 20 мс стерео 16 бит
            loop {
                if stop_thread.load(Ordering::SeqCst) {
                    break;
                }
                match stdout.read(&mut raw) {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut samples = Vec::with_capacity(n / 2);
                        for ch in raw[..n].chunks_exact(2) {
                            let v = i16::from_le_bytes([ch[0], ch[1]]);
                            samples.push(v as f32 / 32768.0);
                        }
                        analyzer.push_interleaved(&samples, 2);
                        shared.set(analyzer.spectrum());
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(LiveCapture {
            spectrum,
            device_name: name,
            inner: Platform {
                child: Some(child),
                stop,
                thread: Some(thread),
            },
        })
    }

    pub fn list_devices() -> Vec<String> {
        let mut out = Vec::new();
        for bin in ["pactl", "wpctl"] {
            if !have(bin) {
                continue;
            }
            let args: &[&str] = if bin == "pactl" {
                &["list", "short", "sources"]
            } else {
                &["status"]
            };
            if let Ok(o) = Command::new(bin).args(args).output() {
                for line in String::from_utf8_lossy(&o.stdout).lines() {
                    let line = line.trim();
                    if !line.is_empty() {
                        out.push(format!("{bin}: {line}"));
                    }
                }
            }
        }
        out
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use anyhow::Result;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

    pub struct Platform {
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for Platform {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    pub fn list_devices() -> Vec<String> {
        vec!["WASAPI loopback: устройство вывода по умолчанию".into()]
    }

    pub fn start(target: CaptureTarget, attack: f32, release: f32) -> Result<LiveCapture> {
        if target == CaptureTarget::Mic {
            anyhow::bail!("микрофон на Windows не поддержан; используйте системный звук");
        }

        let spectrum = SharedSpectrum::new();
        let shared = spectrum.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();

        let thread = std::thread::spawn(move || {
            if let Err(e) = capture_loop(shared, stop_thread, attack, release) {
                eprintln!("WASAPI loopback: {e}");
            }
        });

        Ok(LiveCapture {
            spectrum,
            device_name: "Системный звук (WASAPI loopback)".into(),
            inner: Platform { stop, thread: Some(thread) },
        })
    }

    fn capture_loop(
        shared: SharedSpectrum,
        stop: Arc<AtomicBool>,
        attack: f32,
        release: f32,
    ) -> Result<()> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;

            let channels: u16 = 2;
            let rate: u32 = 48000;
            let block_align = channels * 2;

            let mut format = WAVEFORMATEX {
                wFormatTag: 0xFFFE, // WAVE_FORMAT_EXTENSIBLE
                nChannels: channels,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * block_align as u32,
                nBlockAlign: block_align,
                wBitsPerSample: 16,
                cbSize: 22,
            };

            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                10_000_000,
                0,
                &mut format,
                None,
            )?;

            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;

            let mut analyzer = Analyzer::new(rate, attack, release, true, 1.0);

            while !stop.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(10));
                loop {
                    let packet = capture.GetNextPacketSize().unwrap_or(0);
                    if packet == 0 {
                        break;
                    }
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames: u32 = 0;
                    let mut flags: u32 = 0;
                    if capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                        break;
                    }
                    if frames > 0 && !data.is_null() {
                        let count = frames as usize * channels as usize;
                        let src = std::slice::from_raw_parts(data as *const i16, count);
                        let f: Vec<f32> = src.iter().map(|&v| v as f32 / 32768.0).collect();
                        analyzer.push_interleaved(&f, channels as usize);
                        shared.set(analyzer.spectrum());
                    }
                    let _ = capture.ReleaseBuffer(frames);
                }
            }

            let _ = client.Stop();
            Ok(())
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
mod platform {
    use super::*;
    use anyhow::Result;

    pub struct Platform;

    pub fn start(_t: CaptureTarget, _a: f32, _r: f32) -> Result<LiveCapture> {
        anyhow::bail!("живой захват звука не поддержан на этой платформе")
    }

    pub fn list_devices() -> Vec<String> {
        Vec::new()
    }
}

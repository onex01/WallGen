//! FFT-анализатор: полосы, бит, тишина.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;
use std::sync::Arc;

/// Готовое состояние для шейдера.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Spectrum {
    /// 20–250 Гц, 0..1
    pub bass: f32,
    /// 250–2000 Гц
    pub mid: f32,
    /// 2–12 кГц
    pub treble: f32,
    /// Общая громкость
    pub level: f32,
    /// 1.0 сразу после бита, гаснет
    pub beat: f32,
    /// 0..1 — фаза от бита к биту
    pub beat_phase: f32,
    /// 1.0 если давно тихо
    pub silence: f32,
}

pub struct Analyzer {
    sample_rate: f32,
    window: usize,
    hop: usize,
    fft: Arc<dyn rustfft::Fft<f32>>,
    hann: Vec<f32>,
    pending: Vec<f32>,

    bass_range: (usize, usize),
    mid_range: (usize, usize),
    treble_range: (usize, usize),

    prev_mag: Vec<f32>,
    flux_hist: Vec<f32>,

    attack: f32,
    release: f32,
    auto_gain: bool,
    band_peak: [f32; 3],
    level_peak: f32,

    smoothed: [f32; 3],
    level: f32,
    silence_secs: f32,
    quiet_for: f32,

    beat: f32,
    last_beat_secs: Option<f64>,
    beat_period: f64,
    total_secs: f64,
    gain: f32,
}

impl Analyzer {
    pub fn new(sample_rate: u32, attack: f32, release: f32, auto_gain: bool, gain: f32) -> Self {
        let window = 2048usize;
        let hop = 1024usize;
        let sample_rate_f = sample_rate as f32;

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(window);

        let mut hann = vec![0f32; window];
        for (i, h) in hann.iter_mut().enumerate() {
            *h = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (window - 1) as f32).cos();
        }

        let bin_hz = sample_rate_f / window as f32;
        let range = |lo: f32, hi: f32| {
            let a = ((lo / bin_hz).floor() as usize).max(1);
            let b = ((hi / bin_hz).ceil() as usize).min(window / 2 - 1);
            (a, b.max(a + 1))
        };

        let mut a = Self {
            sample_rate: sample_rate_f,
            window,
            hop,
            fft,
            hann,
            pending: Vec::with_capacity(8192),
            bass_range: range(20.0, 250.0),
            mid_range: range(250.0, 2000.0),
            treble_range: range(2000.0, 12000.0),
            prev_mag: vec![0.0; window / 2],
            flux_hist: Vec::with_capacity(64),
            attack: attack.clamp(0.01, 1.0),
            release: release.clamp(0.01, 1.0),
            auto_gain,
            band_peak: [0.02; 3],
            level_peak: 0.02,
            smoothed: [0.0; 3],
            level: 0.0,
            silence_secs: 3.0,
            quiet_for: 0.0,
            beat: 0.0,
            last_beat_secs: None,
            beat_period: 0.5,
            total_secs: 0.0,
            gain,
        };
        // первая оценка «всего» — чтобы AGC не рвался в начале
        a.quiet_for = 0.0;
        a
    }

    pub fn set_behaviour(&mut self, attack: f32, release: f32, auto_gain: bool, gain: f32) {
        self.attack = attack.clamp(0.01, 1.0);
        self.release = release.clamp(0.01, 1.0);
        self.auto_gain = auto_gain;
        self.gain = gain;
    }

    pub fn spectrum(&self) -> Spectrum {
        Spectrum {
            bass: self.smoothed[0],
            mid: self.smoothed[1],
            treble: self.smoothed[2],
            level: self.level,
            beat: self.beat,
            beat_phase: self.beat_phase(),
            silence: if self.quiet_for > self.silence_secs { 1.0 } else { 0.0 },
        }
    }

    fn beat_phase(&self) -> f32 {
        match self.last_beat_secs {
            Some(last) => {
                let dt = (self.total_secs - last) as f32;
                (dt / self.beat_period.max(0.2) as f32).clamp(0.0, 1.0)
            }
            None => 1.0,
        }
    }

    /// Подмешать моно-семплы. Автоматически обрабатывает окна.
    pub fn push_mono(&mut self, samples: &[f32]) {
        self.pending.extend_from_slice(samples);
        while self.pending.len() >= self.window {
            let chunk: Vec<f32> = self.pending.drain(..self.window).collect();
            self.process_window(&chunk);
            // перекрытие: возвращаем хвост
            let keep = self.window - self.hop;
            let tail: Vec<f32> = chunk[keep..].to_vec();
            let mut restored = tail;
            restored.extend_from_slice(&self.pending);
            self.pending = restored;
            if self.pending.len() < self.window {
                break;
            }
        }
    }

    /// Подмешать interleaved-семплы, свести в моно.
    pub fn push_interleaved(&mut self, samples: &[f32], channels: usize) {
        if channels <= 1 {
            self.push_mono(samples);
            return;
        }
        let mut mono = Vec::with_capacity(samples.len() / channels);
        for frame in samples.chunks_exact(channels) {
            let sum: f32 = frame.iter().sum();
            mono.push(sum / channels as f32);
        }
        self.push_mono(&mono);
    }

    fn process_window(&mut self, samples: &[f32]) {
        let n = self.window;
        let mut buf: Vec<Complex32> = Vec::with_capacity(n);

        // окно Ханна + центрирование
        let mean = samples.iter().sum::<f32>() / n as f32;
        for i in 0..n {
            buf.push(Complex32::new((samples[i] - mean) * self.hann[i], 0.0));
        }

        self.fft.process(&mut buf);

        let half = n / 2;
        let mut mag = vec![0f32; half];
        for i in 1..half {
            mag[i] = buf[i].norm() / (n as f32 * 0.5);
        }

        // --- полосы
        let band = |r: (usize, usize), m: &[f32]| -> f32 {
            let mut sum = 0.0;
            for i in r.0..r.1 {
                sum += m[i] * m[i];
            }
            (sum / (r.1 - r.0).max(1) as f32).sqrt()
        };

        let raw = [
            band(self.bass_range, &mag),
            band(self.mid_range, &mag),
            band(self.treble_range, &mag),
        ];

        // --- AGC: держим пики в разумных пределах
        let decay = 0.985;
        for i in 0..3 {
            self.band_peak[i] = (self.band_peak[i] * decay).max(raw[i]).max(0.004);
        }
        let total_raw = (raw[0] * 1.2 + raw[1] + raw[2] * 0.8) / 3.0;
        self.level_peak = (self.level_peak * decay).max(total_raw).max(0.004);

        let norm = |x: f32, peak: f32| -> f32 {
            // Автогромкость: пик запоминается, но усиление не выводит в «кипение».
            // Целимся в 0.8 от пика — остаётся запас для вспышек на бит.
            let base = if self.auto_gain {
                (peak * 1.15).max(0.01)
            } else {
                0.25
            };
            let v = (x / base).clamp(0.0, 1.0);
            // перцептивная кривая + небольшой «потолок»
            (v.powf(1.15) * 0.85 * self.gain).min(1.0)
        };

        let target = [
            norm(raw[0], self.band_peak[0]),
            norm(raw[1], self.band_peak[1]),
            norm(raw[2], self.band_peak[2]),
        ];
        let target_level = norm(total_raw, self.level_peak);

        // --- сглаживание: быстро вверх, медленно вниз
        let dt = self.hop as f32 / self.sample_rate;
        let a_up = 1.0 - (-dt / (self.attack * 0.35).max(0.001)).exp();
        let a_down = 1.0 - (-dt / (self.release * 1.2).max(0.001)).exp();
        for i in 0..3 {
            let t = target[i];
            let cur = self.smoothed[i];
            let k = if t > cur { a_up } else { a_down };
            self.smoothed[i] = cur + (t - cur) * k;
        }
        {
            let k = if target_level > self.level { a_up } else { a_down };
            self.level += (target_level - self.level) * k;
        }

        // --- тишина
        if target_level < 0.04 {
            self.quiet_for += dt;
        } else {
            self.quiet_for = 0.0;
        }

        // --- бит: спектральный поток
        let mut flux = 0.0;
        for i in 1..half {
            let d = mag[i] - self.prev_mag[i];
            if d > 0.0 {
                flux += d;
            }
        }
        flux /= half as f32;
        self.prev_mag = mag;

        self.flux_hist.push(flux);
        if self.flux_hist.len() > 43 {
            self.flux_hist.remove(0);
        }

        if self.flux_hist.len() >= 8 {
            let mean: f32 = self.flux_hist.iter().sum::<f32>() / self.flux_hist.len() as f32;
            let var: f32 = self
                .flux_hist
                .iter()
                .map(|v| (v - mean) * (v - mean))
                .sum::<f32>()
                / self.flux_hist.len() as f32;
            let threshold = mean + var.sqrt() * 1.4 + 0.0004;

            let refractory = 0.28;
            let ready = match self.last_beat_secs {
                Some(t) => self.total_secs - t > refractory,
                None => true,
            };

            if flux > threshold && ready && target_level > 0.05 {
                if let Some(prev) = self.last_beat_secs {
                    let interval = self.total_secs - prev;
                    if (0.2..2.0).contains(&interval) {
                        // сглаживаем оценку периода
                        self.beat_period = self.beat_period * 0.7 + interval * 0.3;
                    }
                }
                self.last_beat_secs = Some(self.total_secs);
                self.beat = 1.0;
            }
        }

        // затухание импульса бита
        self.beat = (self.beat - dt * 4.0).max(0.0);

        self.total_secs += dt as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq: f32, seconds: f32, sr: u32) -> Vec<f32> {
        let n = (seconds * sr as f32) as usize;
        (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / sr as f32).sin() * 0.5)
            .collect()
    }

    fn click_track(bpm: f32, seconds: f32, sr: u32) -> Vec<f32> {
        let n = (seconds * sr as f32) as usize;
        let period = (60.0 / bpm * sr as f32) as usize;
        let mut out = vec![0f32; n];
        let mut i = 0;
        while i < n {
            for k in 0..((sr as f32 * 0.02) as usize).min(n - i) {
                let env = 1.0 - k as f32 / (sr as f32 * 0.02);
                out[i + k] += env * (k as f32 * 0.7).sin() * 0.9;
            }
            i += period;
        }
        out
    }

    #[test]
    fn bass_tone_lights_bass_band() {
        let mut a = Analyzer::new(48000, 0.35, 0.12, true, 1.0);
        a.push_mono(&tone(80.0, 1.5, 48000));
        let s = a.spectrum();
        assert!(s.bass > 0.5, "bass={} mid={} treble={}", s.bass, s.mid, s.treble);
        assert!(s.bass > s.treble, "бас должен доминировать");
    }

    #[test]
    fn treble_tone_lights_treble_band() {
        let mut a = Analyzer::new(48000, 0.35, 0.12, true, 1.0);
        a.push_mono(&tone(6000.0, 1.5, 48000));
        let s = a.spectrum();
        assert!(s.treble > 0.4, "treble={}", s.treble);
        assert!(s.treble > s.bass, "высокие должны доминировать");
    }

    #[test]
    fn silence_is_detected() {
        let mut a = Analyzer::new(48000, 0.35, 0.12, true, 1.0);
        a.push_mono(&vec![0f32; 48000 * 5]);
        let s = a.spectrum();
        assert!(s.silence > 0.5, "silence={}", s.silence);
        assert!(s.level < 0.1, "level={}", s.level);
    }

    #[test]
    fn beats_are_detected_at_120bpm() {
        let mut a = Analyzer::new(48000, 0.35, 0.12, true, 1.0);
        let track = click_track(120.0, 4.0, 48000);
        let mut hits = 0;
        let step = 1024;
        let mut i = 0;
        let mut max_beat = 0.0f32;
        while i + step <= track.len() {
            a.push_mono(&track[i..i + step]);
            let b = a.spectrum().beat;
            if b > max_beat { max_beat = b; }
            if b > 0.6 {
                hits += 1;
            }
            i += step;
        }
        eprintln!("hits={hits} max_beat={max_beat}");
        // ~120 bpm за 4 секунды = ~8 ударов
        assert!(hits >= 4, "найдено импульсов: {hits}, max_beat={max_beat}");
    }
}

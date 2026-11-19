//! Чтение WAV: источники для тестов, видео-экспорта и превью.

use anyhow::{Context, Result};
use std::path::Path;

pub struct WavSource {
    samples: Vec<f32>,
    channels: usize,
    sample_rate: u32,
    /// Позиция чтения в кадрах.
    cursor: usize,
}

impl WavSource {
    pub fn open(path: &Path) -> Result<Self> {
        let mut reader = hound::WavReader::open(path)
            .with_context(|| format!("не удалось открыть WAV {}", path.display()))?;
        let spec = reader.spec();

        let channels = spec.channels as usize;
        let sample_rate = spec.sample_rate;

        let samples: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => reader
                .samples::<f32>()
                .collect::<std::result::Result<Vec<_>, _>>()
                .context("ошибка чтения float-семплов")?,
            hound::SampleFormat::Int => {
                let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
                reader
                    .samples::<i32>()
                    .map(|s| s.map(|v| v as f32 / max))
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .context("ошибка чтения int-семплов")?
            }
        };

        Ok(Self {
            samples,
            channels,
            sample_rate,
            cursor: 0,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn duration_secs(&self) -> f32 {
        let frames = self.samples.len() / self.channels.max(1);
        frames as f32 / self.sample_rate as f32
    }

    pub fn reset(&mut self) {
        self.cursor = 0;
    }

    /// Прочитать следующий кусок (interleaved) длиной `frames` кадров.
    /// Возвращает пустой вектор в конце файла.
    pub fn next_chunk(&mut self, frames: usize) -> Vec<f32> {
        let start = self.cursor * self.channels;
        let end = ((self.cursor + frames) * self.channels).min(self.samples.len());
        if start >= self.samples.len() {
            return Vec::new();
        }
        let out = self.samples[start..end].to_vec();
        self.cursor += (end - start) / self.channels.max(1);
        out
    }

    /// Все семплы (interleaved) — удобно для анализа целого трека.
    pub fn all(&self) -> &[f32] {
        &self.samples
    }

    /// Моно-дорожка.
    pub fn mono(&self) -> Vec<f32> {
        if self.channels <= 1 {
            return self.samples.clone();
        }
        self.samples
            .chunks_exact(self.channels)
            .map(|f| f.iter().sum::<f32>() / self.channels as f32)
            .collect()
    }
}

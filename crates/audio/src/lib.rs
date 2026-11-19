//! Анализ звука для реакции обоев на музыку.
//!
//! Источники:
//! - `file` — WAV (детерминированно, для тестов и видео-экспорта);
//! - `system` — системный вывод (loopback): любой плеер;
//! - `mic` — микрофон (необязательный режим).

mod analyzer;
mod live;
mod wav;

mod platform {
    pub use crate::live::Platform;
}

pub use analyzer::{Analyzer, Spectrum};
pub use live::{AudioError, CaptureTarget, ExternalCapture, LiveCapture, SharedSpectrum};
pub use wav::WavSource;

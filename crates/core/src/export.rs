//! Сохранение результата на диск.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub fn save_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("не удалось создать папку {}", dir.display()))?;
        }
    }
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .context("неверный размер буфера изображения")?;
    img.save(path)
        .with_context(|| format!("не удалось записать {}", path.display()))?;
    Ok(())
}

/// Путь по умолчанию: `wallpapers/<generator>-<seed>-<w>x<h>.png`.
pub fn default_path(generator: &str, seed: u32, width: u32, height: u32) -> PathBuf {
    PathBuf::from("wallpapers").join(format!("{generator}-{seed:08x}-{width}x{height}.png"))
}

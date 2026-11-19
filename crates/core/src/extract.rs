//! Извлечение палитры из готовой картинки (k-means в RGB).

use anyhow::{Context, Result, bail};
use std::path::Path;

/// Найденные цвета, отсортированные по убыванию площади.
pub struct Extracted {
    /// (r, g, b, доля площади 0..1)
    pub colors: Vec<([u8; 3], f32)>,
}

impl Extracted {
    pub fn hex(&self) -> Vec<String> {
        self.colors
            .iter()
            .map(|(c, _)| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
            .collect()
    }

    /// TOML-фрагмент для вставки в рецепт.
    pub fn to_recipe_toml(&self) -> String {
        let stops = self
            .hex()
            .iter()
            .map(|h| format!("\"{h}\""))
            .collect::<Vec<_>>()
            .join(", ");
        format!("[colors]\npalette = [{stops}]\nreverse = false\n")
    }
}

/// Прочитать картинку, уменьшить и кластеризовать в `k` цветов.
pub fn extract_from_file(path: &Path, k: usize) -> Result<Extracted> {
    let img = image::open(path)
        .with_context(|| format!("не удалось открыть {}", path.display()))?
        .to_rgb8();

    // уменьшаем — k-means на миллионах пикселей не нужен
    let thumb = image::imageops::thumbnail(&img, 256, 256);
    let px: Vec<[f32; 3]> = thumb
        .pixels()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    if px.is_empty() {
        bail!("пустая картинка");
    }

    let k = k.clamp(2, 12).min(px.len());
    let mut centers: Vec<[f32; 3]> = (0..k)
        .map(|i| {
            // детерминированный разброс стартовых центров по картинке
            let idx = (i * px.len() / k) % px.len();
            px[idx]
        })
        .collect();

    let mut labels = vec![0usize; px.len()];
    for _ in 0..24 {
        let mut changed = false;
        for (i, p) in px.iter().enumerate() {
            let mut best = 0;
            let mut best_d = f32::MAX;
            for (j, c) in centers.iter().enumerate() {
                let d = dist2(p, c);
                if d < best_d {
                    best_d = d;
                    best = j;
                }
            }
            if labels[i] != best {
                labels[i] = best;
                changed = true;
            }
        }

        let mut sums = vec![[0f32; 3]; k];
        let mut counts = vec![0usize; k];
        for (i, p) in px.iter().enumerate() {
            let l = labels[i];
            sums[l][0] += p[0];
            sums[l][1] += p[1];
            sums[l][2] += p[2];
            counts[l] += 1;
        }
        for j in 0..k {
            if counts[j] > 0 {
                let c = &mut centers[j];
                c[0] = sums[j][0] / counts[j] as f32;
                c[1] = sums[j][1] / counts[j] as f32;
                c[2] = sums[j][2] / counts[j] as f32;
            }
        }
        if !changed {
            break;
        }
    }

    let mut counts = vec![0usize; k];
    for &l in &labels {
        counts[l] += 1;
    }

    let total = px.len() as f32;
    let mut items: Vec<([u8; 3], f32)> = centers
        .iter()
        .zip(counts.iter())
        .filter(|(_, c)| **c > 0)
        .map(|(c, &n)| {
            (
                [
                    c[0].round().clamp(0.0, 255.0) as u8,
                    c[1].round().clamp(0.0, 255.0) as u8,
                    c[2].round().clamp(0.0, 255.0) as u8,
                ],
                n as f32 / total,
            )
        })
        .collect();

    items.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    // упорядочим по яркости — так палитра «тень -> свет»
    items.sort_by_key(|(c, _)| luminance(*c));

    Ok(Extracted { colors: items })
}

fn dist2(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    let dr = a[0] - b[0];
    let dg = a[1] - b[1];
    let db = a[2] - b[2];
    dr * dr + dg * dg + db * db
}

fn luminance(c: [u8; 3]) -> u32 {
    (c[0] as u32 * 2126 + c[1] as u32 * 7152 + c[2] as u32 * 722) / 10000
}

//! Генератор абстрактных обоев.
//!
//! Ядро не зависит от платформы: CLI, desktop (egui) и Android используют
//! один и тот же рендер-граф на WGSL.

pub mod export;
pub mod extract;
pub mod gpu;
pub mod i18n;
pub mod palette;
pub mod recipe;
pub mod template;
mod template_data;
pub mod render;

pub use gpu::Gpu;

/// Реэкспорт wgpu — Android-крейт использует тот же самый API.
pub use wgpu;
pub use wgpu::rwh as raw_window_handle;
pub use recipe::{GeneratorKind, Recipe};
pub use template::Template;
pub use render::Renderer;

use anyhow::Result;

/// Одноразовая генерация: создать GPU-контекст и отрисовать рецепт.
pub fn generate(recipe: &Recipe) -> Result<Vec<u8>> {
    let gpu = Gpu::new_headless()?;
    let mut renderer = Renderer::new(gpu, recipe.output.width, recipe.output.height)?;
    renderer.render(recipe)
}

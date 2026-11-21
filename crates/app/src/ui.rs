//! Общие элементы интерфейса.

use wallgen_core::i18n::{tr, trf};
use eframe::egui;

use crate::state::App;
use wallgen_core::palette;

/// Слайдер с подписью; возвращает true, если значение изменилось.
pub fn slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    text: &str,
) -> bool {
    ui.add(egui::Slider::new(value, range).text(text)).changed()
}

/// Индикатор полосы спектра.
pub fn meter(ui: &mut egui::Ui, label: &str, value: f32, color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.add_sized([42.0, 14.0], egui::Label::new(egui::RichText::new(label).small()));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(120.0), 12.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 3.0, egui::Color32::from_rgb(28, 28, 32));
        let mut filled = rect;
        filled.set_width(rect.width() * value.clamp(0.0, 1.0));
        ui.painter().rect_filled(filled, 3.0, color);
    });
}

/// Палитра в виде цветных прямоугольников.
pub fn swatches(ui: &mut egui::Ui, name: &str) {
    if let Some(p) = palette::Palette::find(name) {
        ui.horizontal(|ui| {
            for c in p.stops {
                let color = egui::Color32::from_rgb(
                    ((c >> 16) & 0xff) as u8,
                    ((c >> 8) & 0xff) as u8,
                    (c & 0xff) as u8,
                );
                let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 16.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 3.0, color);
            }
        });
    }
}

/// Панель выбора разрешения (ручной ввод + пресеты + «под мой экран»).
pub fn resolution_picker(ui: &mut egui::Ui, app: &mut App, ctx: &egui::Context) {
    ui.label(tr("Быстрый выбор:"));
    ui.horizontal_wrapped(|ui| {
        for (w, h) in [
            (1920u32, 1080u32),
            (2560, 1440),
            (3840, 2160),
            (5120, 2880),
            (1440, 3440),
            (1080, 2400),
        ] {
            let selected = app.recipe.output.width == w && app.recipe.output.height == h;
            if ui.selectable_label(selected, format!("{w}x{h}")).clicked() {
                app.recipe.output.width = w;
                app.recipe.output.height = h;
                app.aspect_ratio = w as f32 / h as f32;
                app.preview.dirty = true;
            }
        }
    });

    ui.add_space(4.0);
    ui.label(tr("Своё разрешение:"));
    ui.horizontal(|ui| {
        ui.label(tr("Ширина"));
        let rw = ui.add(
            egui::DragValue::new(&mut app.recipe.output.width)
                .speed(4.0)
                .range(16..=16384),
        );
        ui.label(tr("Высота"));
        let rh = ui.add(
            egui::DragValue::new(&mut app.recipe.output.height)
                .speed(4.0)
                .range(16..=16384),
        );

        if app.lock_aspect {
            if rw.changed() {
                let w = app.recipe.output.width as f32;
                app.recipe.output.height =
                    (w / app.aspect_ratio).round().clamp(16.0, 16384.0) as u32;
            } else if rh.changed() {
                let h = app.recipe.output.height as f32;
                app.recipe.output.width =
                    (h * app.aspect_ratio).round().clamp(16.0, 16384.0) as u32;
            }
        }
        if rw.changed() || rh.changed() {
            app.preview.dirty = true;
        }
    });

    ui.horizontal(|ui| {
        if ui.checkbox(&mut app.lock_aspect, tr("Держать пропорции")).changed() && app.lock_aspect {
            app.aspect_ratio =
                app.recipe.output.width as f32 / app.recipe.output.height.max(1) as f32;
        }
        if ui.button(tr("Под мой экран")).clicked() {
            let (mw, mh, ppp) = ctx.input(|i| {
                let vp = i.viewport();
                let size = vp.monitor_size.unwrap_or(egui::vec2(1920.0, 1080.0));
                (
                    size.x,
                    size.y,
                    vp.native_pixels_per_point.unwrap_or(1.0),
                )
            });
            let w = (mw * ppp).round().clamp(16.0, 16384.0) as u32;
            let h = (mh * ppp).round().clamp(16.0, 16384.0) as u32;
            app.recipe.output.width = w;
            app.recipe.output.height = h;
            app.aspect_ratio = w as f32 / h as f32;
            app.preview.dirty = true;
            app.status = trf(
                "Разрешение под экран: {w}x{h}",
                &[("w", w.to_string()), ("h", h.to_string())],
            );
        }
    });

    ui.label(
        egui::RichText::new(trf(
            "Итог: {}x{} ({:.2} Мпикс)",
            &[
                ("", app.recipe.output.width.to_string()),
                ("", app.recipe.output.height.to_string()),
                (
                    "",
                    format!(
                        "{:.2}",
                        app.recipe.output.width as f32 * app.recipe.output.height as f32
                            / 1_000_000.0
                    ),
                ),
            ],
        ))
        .small()
        .weak(),
    );
}

/// Показ превью с сохранением пропорций.
pub fn preview_view(ui: &mut egui::Ui, app: &mut App) {
    if let Some(tex) = &app.preview.texture {
        let avail = ui.available_size();
        let size = tex.size_vec2();
        let scale = (avail.x / size.x).min(avail.y / size.y).min(1.0);
        ui.centered_and_justified(|ui| {
            ui.add(egui::Image::new((tex.id(), size * scale)).corner_radius(4.0));
        });
    } else {
        ui.centered_and_justified(|ui| ui.label(tr("Нет превью")));
    }
}

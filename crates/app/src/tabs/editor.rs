//! Вкладка «Генератор»: тип, вариант, параметры, цвет и эффекты.

use wallgen_core::i18n::tr;
use eframe::egui;
use wallgen_core::palette::Palette;
use wallgen_core::recipe::{GeneratorKind, PaletteSpec};

use crate::state::App;
use crate::ui;

pub fn show(ui: &mut egui::Ui, app: &mut App, ctx: &egui::Context) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        let before = app.recipe.to_toml().unwrap_or_default();

        ui.heading(tr("Генератор"));
        egui::ComboBox::from_label(tr("Тип"))
            .selected_text(app.recipe.generator.kind.name())
            .show_ui(ui, |ui| {
                for kind in GeneratorKind::ALL {
                    if ui
                        .selectable_label(
                            app.recipe.generator.kind == kind,
                            format!("{} — {}", kind.name(), kind.description()),
                        )
                        .clicked()
                    {
                        app.set_generator(kind);
                    }
                }
            });

        // варианты — сеткой
        let kind = app.recipe.generator.kind;
        ui.label(tr("Вариант:"));
        ui.horizontal_wrapped(|ui| {
            for (i, v) in kind.variants().iter().enumerate() {
                let idx = i as u32;
                if ui
                    .selectable_label(app.recipe.generator.variant == idx, *v)
                    .clicked()
                {
                    app.recipe.generator.variant = idx;
                    app.preview.dirty = true;
                }
            }
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(tr("Сид"));
            if ui
                .add(egui::DragValue::new(&mut app.recipe.generator.seed).speed(1.0))
                .changed()
            {
                app.preview.dirty = true;
            }
            if ui.button(tr("Другой")).clicked() {
                app.randomize_seed();
            }
        });

        ui.separator();
        let g = &mut app.recipe.generator;
        let mut changed = false;
        changed |= ui::slider(ui, &mut g.scale, 0.2..=3.0, tr("Масштаб"));
        changed |= ui::slider(ui, &mut g.warp, 0.0..=2.0, tr("Искажение"));
        changed |= ui::slider(ui, &mut g.bands, 1.0..=24.0, tr("Слои / плотность"));
        changed |= ui::slider(ui, &mut g.gloss, 0.0..=1.0, tr("Глянец"));
        changed |= ui::slider(ui, &mut g.detail, 1.0..=7.0, tr("Детализация"));
        changed |= ui::slider(ui, &mut g.contrast, 0.5..=2.0, tr("Контраст"));
        if changed {
            app.preview.dirty = true;
        }

        ui.separator();
        ui.heading(tr("Цвет"));
        if ui
            .checkbox(&mut app.recipe.colors.reverse, tr("Инвертировать палитру"))
            .changed()
        {
            app.preview.dirty = true;
        }

        let current = match &app.recipe.colors.palette {
            PaletteSpec::Name(n) => n.clone(),
            PaletteSpec::Stops(_) => tr("своя").to_string(),
        };
        egui::ComboBox::from_label(tr("Палитра"))
            .selected_text(current.clone())
            .show_ui(ui, |ui| {
                for name in Palette::names() {
                    if ui.selectable_label(current == name, name).clicked() {
                        app.recipe.colors.palette = PaletteSpec::Name(name.to_string());
                        app.preview.dirty = true;
                    }
                }
            });
        if let PaletteSpec::Name(name) = &app.recipe.colors.palette {
            let name = name.clone();
            ui::swatches(ui, &name);
        }

        ui.horizontal(|ui| {
            let mut hex = match &app.recipe.colors.palette {
                PaletteSpec::Stops(s) => s.join(","),
                _ => String::new(),
            };
            ui.label(tr("Свои цвета"));
            if ui
                .add(egui::TextEdit::singleline(&mut hex).hint_text("#ff0066,#220044,#00ccff"))
                .changed()
            {
                let stops: Vec<String> = hex
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if stops.is_empty() {
                    app.recipe.colors.palette = PaletteSpec::Name("monty".into());
                } else {
                    app.recipe.colors.palette = PaletteSpec::Stops(stops);
                }
                app.preview.dirty = true;
            }
        });

        ui.separator();
        ui.heading(tr("Эффекты"));
        let p = &mut app.recipe;
        let mut fx = false;
        fx |= ui::slider(ui, &mut p.blur.radius, 0.0..=120.0, tr("Размытие, px"));
        fx |= ui::slider(ui, &mut p.noise.amount, 0.0..=0.3, tr("Зерно"));
        fx |= ui::slider(ui, &mut p.noise.size, 0.5..=4.0, tr("Размер зерна"));
        fx |= ui::slider(ui, &mut p.post.vignette, 0.0..=1.0, tr("Виньетка"));
        fx |= ui::slider(ui, &mut p.post.bloom, 0.0..=1.5, tr("Свечение"));
        fx |= ui::slider(ui, &mut p.post.chromatic, 0.0..=1.0, tr("Аберрация"));
        fx |= ui::slider(ui, &mut p.post.saturation, 0.0..=2.0, tr("Насыщенность"));
        fx |= ui::slider(ui, &mut p.post.brightness, 0.3..=2.0, tr("Яркость"));
        fx |= ui::slider(ui, &mut p.post.hue_shift, -0.5..=0.5, tr("Сдвиг тона"));
        if ui.checkbox(&mut p.post.dither, tr("Дизеринг (без бандинга)")).changed() {
            fx = true;
        }
        if fx {
            app.preview.dirty = true;
        }

        ui.separator();
        ui.heading(tr("Вывод"));
        ui::resolution_picker(ui, app, ctx);
        ui.horizontal(|ui| {
            ui.label(tr("Качество превью"));
            if ui
                .add(egui::Slider::new(&mut app.preview_width, 320..=1600).text("px"))
                .changed()
            {
                app.preview.dirty = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Папка"));
            let mut text = app.output_dir.display().to_string();
            if ui.text_edit_singleline(&mut text).changed() {
                app.output_dir = std::path::PathBuf::from(text);
            }
        });

        if before != app.recipe.to_toml().unwrap_or_default() {
            app.preview.dirty = true;
        }
    });
}

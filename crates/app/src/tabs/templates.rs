//! Вкладка «Шаблоны»: галерея миниатюр по категориям.

use wallgen_core::i18n::tr;
use std::collections::HashMap;

use eframe::egui;

use crate::state::App;

pub struct Thumbnails {
    cache: HashMap<String, egui::TextureHandle>,
    pub loading: bool,
}

impl Default for Thumbnails {
    fn default() -> Self {
        Self {
            cache: HashMap::new(),
            loading: false,
        }
    }
}

impl Thumbnails {
    pub fn get(&self, slug: &str) -> Option<&egui::TextureHandle> {
        self.cache.get(slug)
    }

    /// Догенерировать миниатюры (по одной за вызов, чтобы не блокировать UI).
    pub fn ensure(&mut self, app: &mut App, ctx: &egui::Context, budget: usize) {
        let missing: Vec<String> = app
            .templates
            .iter()
            .filter(|t| !self.cache.contains_key(&t.slug))
            .map(|t| t.slug.clone())
            .collect();
        if missing.is_empty() {
            self.loading = false;
            return;
        }
        self.loading = true;

        let Some(renderer) = app.renderer.as_mut() else {
            return;
        };

        let tw = 256u32;
        for slug in missing.iter().take(budget) {
            let Some(t) = app.templates.iter().find(|t| &t.slug == slug) else {
                continue;
            };
            let mut preview = t.recipe.clone();
            let aspect = preview.output.width as f32 / preview.output.height as f32;
            preview.output.width = tw;
            preview.output.height = ((tw as f32 / aspect).round() as u32).max(16);
            preview.animation.enabled = true;

            if let Ok(pixels) = renderer.render_at(&preview, 0.0) {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [preview.output.width as usize, preview.output.height as usize],
                    &pixels,
                );
                let tex = ctx.load_texture(slug, img, egui::TextureOptions::LINEAR);
                self.cache.insert(slug.clone(), tex);
            }
        }
        ctx.request_repaint();
    }
}

pub fn show(ui: &mut egui::Ui, app: &mut App, thumbs: &mut Thumbnails, _ctx: &egui::Context) {
    ui.horizontal(|ui| {
        ui.heading(tr("Шаблоны"));
        ui.separator();
        if ui
            .selectable_label(app.template_filter.is_none(), tr("Все"))
            .clicked()
        {
            app.template_filter = None;
        }
        for cat in wallgen_core::template::categories() {
            let selected = app.template_filter.as_deref() == Some(cat);
            if ui
                .selectable_label(selected, wallgen_core::template::category_title(cat))
                .clicked()
            {
                app.template_filter = if selected {
                    None
                } else {
                    Some(cat.to_string())
                };
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if thumbs.loading {
                ui.spinner();
            }
            ui.label(format!("{} шт.", app.templates.len()));
        });
    });

    ui.separator();

    egui::ScrollArea::vertical().show(ui, |ui| {
        let filter = app.template_filter.clone();
        let mut current_cat = String::new();

        // собираем элементы заранее, чтобы не держать заимствование app
        let items: Vec<(String, String, String, String)> = app
            .templates
            .iter()
            .filter(|t| filter.as_deref().map_or(true, |c| t.category == c))
            .map(|t| {
                (
                    t.slug.clone(),
                    t.name.clone(),
                    t.category.clone(),
                    t.description.clone(),
                )
            })
            .collect();

        ui.horizontal_wrapped(|ui| {
            for (slug, name, category, _desc) in &items {
                if *category != current_cat && filter.is_none() {
                    current_cat = category.clone();
                }

                let tex = thumbs.get(slug).cloned();
                let card_w = 232.0;
                ui.allocate_ui(egui::vec2(card_w, 168.0), |ui| {
                    ui.vertical(|ui| {
                        let response = if let Some(tex) = tex {
                            let size = tex.size_vec2();
                            let scale = card_w / size.x;
                            ui.add(
                                egui::Image::new((tex.id(), size * scale))
                                    .corner_radius(6.0)
                                    .sense(egui::Sense::click()),
                            )
                        } else {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(card_w, card_w * 0.5625),
                                egui::Sense::click(),
                            );
                            ui.painter()
                                .rect_filled(rect, 6.0, egui::Color32::from_rgb(32, 32, 38));
                            resp
                        };

                        if response.clicked() {
                            app.apply_template(slug);
                        }
                        if response.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }

                        ui.label(egui::RichText::new(name).size(12.5));
                        ui.label(
                            egui::RichText::new(slug.as_str())
                                .size(10.5)
                                .weak(),
                        );
                    });
                });
            }
        });
    });
}

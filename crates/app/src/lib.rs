//! wallgen — графический редактор и живые обои.
//!
//! Крейт — библиотека: единый бинарник `wallgen` открывает редактор
//! через [`run`].

use wallgen_core::i18n::tr;
mod state;
mod tabs;
mod ui;

use anyhow::Result;
use eframe::egui;

use wallgen_core::i18n::{set_lang, trf, Lang};

use state::{App, Tab};
use tabs::templates::Thumbnails;

/// Открыть окно редактора. Блокирует поток до закрытия окна.
pub fn run() -> Result<()> {
    // язык интерфейса: WALLGEN_LANG или локаль системы
    set_lang(Lang::detect());

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([980.0, 640.0])
            .with_title("wallgen — генератор обоев")
            .with_icon(app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "wallgen",
        options,
        Box::new(|cc| Ok(Box::new(WallgenApp::new(cc.egui_ctx.clone())))),
    )
    .map_err(|e| {
        anyhow::anyhow!(trf(
            "не удалось открыть окно: {e}",
            &[("e", e.to_string())],
        ))
    })
}

/// Иконка окна из встроенного PNG.
fn app_icon() -> egui::IconData {
    const ICON: &[u8] = include_bytes!("../../../assets/icon-pc.png");
    match image::load_from_memory(ICON) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            egui::IconData {
                rgba: rgba.into_raw(),
                width: w,
                height: h,
            }
        }
        Err(_) => egui::IconData {
            rgba: vec![0; 4],
            width: 1,
            height: 1,
        },
    }
}

struct WallgenApp {
    app: App,
    thumbs: Thumbnails,
}

impl WallgenApp {
    fn new(ctx: egui::Context) -> Self {
        let mut app = App::new();
        app.start_live_status_poller(ctx);
        Self {
            app,
            thumbs: Thumbnails::default(),
        }
    }
}

impl eframe::App for WallgenApp {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.app.poll_live_status();

        // --- анимация: продвигаем время по реальным часам
        if self.app.animation_running {
            let now = std::time::Instant::now();
            if let Some(prev) = self.app.last_frame {
                let dt = now.duration_since(prev).as_secs_f32().min(0.1);
                self.app.anim_time += dt;
                self.app.preview.dirty = true;
            }
            self.app.last_frame = Some(now);
        } else {
            self.app.last_frame = None;
        }

        // --- звук
        self.app.poll_audio();

        // --- рендер и текстура превью (до отрисовки UI, чтобы кадр был виден сразу)
        let fps = self.app.target_fps();
        let anim_due = self
            .app
            .last_render
            .map(|t| t.elapsed().as_secs_f64() >= 1.0 / fps.max(1) as f64)
            .unwrap_or(true);

        let should_render = if self.app.animation_running {
            fps > 0 && anim_due
        } else {
            self.app.preview.dirty
        };

        if should_render {
            self.app.render_preview();
            self.app.last_render = Some(std::time::Instant::now());
        }

        if let Some((w, h, pixels)) = self.app.last_pixels.take() {
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels);
            match &mut self.app.preview.texture {
                Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                None => {
                    self.app.preview.texture =
                        Some(ctx.load_texture("preview", img, egui::TextureOptions::LINEAR))
                }
            }
        }

        // --- верхняя панель
        egui::Panel::top("top").show(root, |ui| {
            ui.horizontal(|ui| {
                ui.heading("wallgen");
                ui.separator();
                for (tab, label) in [
                    (Tab::Editor, tr("Генератор")),
                    (Tab::Templates, tr("Шаблоны")),
                    (Tab::Live, tr("Живые обои")),
                    (Tab::Power, tr("Энергосбережение")),
                ] {
                    if ui
                        .selectable_label(self.app.tab == tab, label)
                        .clicked()
                    {
                        self.app.tab = tab;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // переключатель языка: RU / EN
                    let mut lang = self.app.lang;
                    egui::ComboBox::from_id_salt("lang")
                        .selected_text(lang.code().to_uppercase())
                        .width(52.0)
                        .show_ui(ui, |ui| {
                            for option in [Lang::Ru, Lang::En] {
                                if ui
                                    .selectable_label(lang == option, option.code().to_uppercase())
                                    .clicked()
                                {
                                    lang = option;
                                }
                            }
                        });
                    if lang != self.app.lang {
                        self.app.lang = lang;
                        set_lang(lang);
                    }
                    if ui.button(tr("Перерисовать")).clicked() {
                        self.app.preview.dirty = true;
                    }
                    if ui.button(tr("Сохранить PNG")).clicked() {
                        self.app.export_full();
                    }
                    if ui.button(tr("Случайный сид")).clicked() {
                        self.app.randomize_seed();
                    }
                });
            });
        });

        // --- нижняя панель
        egui::Panel::bottom("bottom").show(root, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.app.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(&self.app.gpu_label).small().weak());
                });
            });
        });

        // --- правая панель с настройками (только для генератора и шаблонов)
        if matches!(self.app.tab, Tab::Editor | Tab::Templates) {
            egui::Panel::right("right")
                .resizable(true)
                .default_size(360.0)
                .show(root, |ui| match self.app.tab {
                    Tab::Editor => tabs::editor::show(ui, &mut self.app, &ctx),
                    Tab::Templates => {
                        // галерея занимает основную область, справа — краткая сводка
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.heading(tr("Текущий рецепт"));
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}[{}]  seed {}",
                                    self.app.recipe.generator.kind.name(),
                                    self.app.recipe.generator.variant,
                                    self.app.recipe.generator.seed
                                ))
                                .small(),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(self.app.recipe.to_toml().unwrap_or_default())
                                    .monospace()
                                    .size(10.0),
                            );
                        });
                    }
                    _ => {}
                });
        }

        // --- основная область
        egui::CentralPanel::default_margins().show(root, |ui| {
            if self.app.tab == Tab::Templates {
                self.thumbs.ensure(&mut self.app, &ctx, 3);
                tabs::templates::show(ui, &mut self.app, &mut self.thumbs, &ctx);
            } else {
                let needs_bottom = matches!(self.app.tab, Tab::Live | Tab::Power);
                let preview_h = if needs_bottom {
                    ui.available_size().y * 0.55
                } else {
                    ui.available_size().y
                };
                ui.allocate_ui(egui::vec2(ui.available_size().x, preview_h), |ui| {
                    ui::preview_view(ui, &mut self.app);
                });
                if needs_bottom {
                    ui.separator();
                    match self.app.tab {
                        Tab::Live => tabs::live::show(ui, &mut self.app, &ctx),
                        Tab::Power => tabs::power::show(ui, &mut self.app, &ctx),
                        _ => {}
                    }
                }
            }
        });

        if self.app.animation_running {
            ctx.request_repaint();
        }
    }
}

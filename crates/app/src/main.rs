//! wallgen-gui — desktop-приложение (Linux/Windows) с живым превью.

use std::path::PathBuf;

use anyhow::Result;
use eframe::egui;
use wallgen_core::recipe::{GeneratorKind, PaletteSpec, Recipe};
use wallgen_core::render::Renderer;
use wallgen_core::{Gpu, export, palette};

fn main() -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 860.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("wallgen — генератор обоев"),
        ..Default::default()
    };

    eframe::run_native(
        "wallgen",
        options,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
    .map_err(|e| anyhow::anyhow!("не удалось открыть окно: {e}"))
}

struct App {
    renderer: Option<Renderer>,
    recipe: Recipe,
    texture: Option<egui::TextureHandle>,
    pending: Option<(u32, u32, Vec<u8>)>,
    status: String,
    dirty: bool,
    preview_width: u32,
    aspect_ratio: f32,
    lock_aspect: bool,
    output_dir: PathBuf,
    exported: Vec<PathBuf>,
    gpu_label: String,
}

impl App {
    fn new() -> Self {
        let mut recipe = wallgen_core::recipe::preset("flow").unwrap_or_default();
        recipe.output.width = 2560;
        recipe.output.height = 1440;
        let recipe_w = recipe.output.width as f32;
        let recipe_h = recipe.output.height as f32;

        let (renderer, gpu_label) = match Gpu::new_headless() {
            Ok(gpu) => {
                let label = format!("{} [{:?}]", gpu.info.name, gpu.info.backend);
                match Renderer::new(gpu, 1024, 576) {
                    Ok(r) => (Some(r), label),
                    Err(e) => (None, format!("ошибка: {e}")),
                }
            }
            Err(e) => (None, format!("нет GPU: {e}")),
        };

        let mut app = Self {
            renderer,
            recipe,
            texture: None,
            pending: None,
            status: "Готово".into(),
            dirty: true,
            preview_width: 1024,
            aspect_ratio: recipe_w / recipe_h,
            lock_aspect: true,
            output_dir: PathBuf::from("wallpapers"),
            exported: Vec::new(),
            gpu_label,
        };
        app.render_preview();
        app
    }

    fn preview_size(&self) -> (u32, u32) {
        let aspect = self.recipe.output.width as f32 / self.recipe.output.height as f32;
        let w = self.preview_width;
        let h = ((w as f32 / aspect).round() as u32).max(16);
        (w, h)
    }

    fn render_preview(&mut self) {
        let (w, h) = self.preview_size();
        let Some(renderer) = self.renderer.as_mut() else {
            self.status = "Рендер недоступен: нет GPU".into();
            return;
        };

        let mut preview = self.recipe.clone();
        preview.output.width = w;
        preview.output.height = h;

        let started = std::time::Instant::now();
        match renderer.render(&preview) {
            Ok(pixels) => {
                self.pending = Some((w, h, pixels));
                self.status = format!(
                    "Превью {w}x{h} за {} мс",
                    started.elapsed().as_millis()
                );
            }
            Err(e) => self.status = format!("Ошибка рендера: {e}"),
        }
        self.dirty = false;
    }

    fn export_full(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            self.status = "Экспорт недоступен: нет GPU".into();
            return;
        };
        let started = std::time::Instant::now();
        let (w, h) = (self.recipe.output.width, self.recipe.output.height);

        match renderer.render(&self.recipe) {
            Ok(pixels) => {
                let name = format!(
                    "{}-{:08x}-{w}x{h}.png",
                    self.recipe.generator.kind.name(),
                    self.recipe.generator.seed
                );
                let path = self.output_dir.join(name);
                match export::save_png(&path, w, h, &pixels) {
                    Ok(()) => {
                        self.status = format!(
                            "Сохранено {w}x{h} за {:.1} с: {}",
                            started.elapsed().as_secs_f32(),
                            path.display()
                        );
                        self.exported.push(path);
                    }
                    Err(e) => self.status = format!("Ошибка записи: {e}"),
                }
            }
            Err(e) => self.status = format!("Ошибка экспорта: {e}"),
        }
    }

    fn apply_preset(&mut self, name: &str) {
        if let Ok(mut r) = wallgen_core::recipe::preset(name) {
            let (w, h) = (self.recipe.output.width, self.recipe.output.height);
            r.output.width = w;
            r.output.height = h;
            self.recipe = r;
            self.aspect_ratio = w as f32 / h as f32;
            self.dirty = true;
        }
    }

    fn randomize_seed(&mut self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u32)
            .unwrap_or(1);
        let mut x = now;
        x ^= x >> 16;
        x = x.wrapping_mul(0x21f0_aaad);
        x ^= x >> 15;
        self.recipe.generator.seed = x;
        self.dirty = true;
    }
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        // обновляем текстуру из свежих пикселей
        if let Some((w, h, pixels)) = self.pending.take() {
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels);
            match &mut self.texture {
                Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ctx.load_texture(
                        "preview",
                        img,
                        egui::TextureOptions::LINEAR,
                    ))
                }
            }
        }

        egui::Panel::top("top").show(root, |ui| {
            ui.horizontal(|ui| {
                ui.heading("wallgen");
                ui.separator();
                ui.label("Пресеты:");
                for name in ["flow", "aurora", "sunset", "marble", "neon", "celestial", "geometry"] {
                    if ui.button(name).clicked() {
                        self.apply_preset(name);
                    }
                }
                ui.separator();
                if ui.button("Случайный сид").clicked() {
                    self.randomize_seed();
                }
                if ui.button("Перерисовать").clicked() {
                    self.dirty = true;
                }
            });
        });

        egui::Panel::bottom("bottom").show(root, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(&self.gpu_label);
                });
            });
        });

        egui::Panel::right("controls")
            .resizable(true)
            .default_size(340.0)
            .show(root, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let before = self.recipe.to_toml().unwrap_or_default();

                    ui.heading("Генератор");
                    egui::ComboBox::from_label("Тип")
                        .selected_text(self.recipe.generator.kind.name())
                        .show_ui(ui, |ui| {
                            for kind in GeneratorKind::ALL {
                                ui.selectable_value(
                                    &mut self.recipe.generator.kind,
                                    kind,
                                    format!("{} — {}", kind.name(), kind.description()),
                                );
                            }
                        });

                    ui.horizontal(|ui| {
                        ui.label("Сид");
                        ui.add(egui::DragValue::new(&mut self.recipe.generator.seed).speed(1.0));
                    });
                    ui.add(
                        egui::Slider::new(&mut self.recipe.generator.scale, 0.2..=3.0)
                            .text("Масштаб"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.generator.warp, 0.0..=2.0).text("Искажение"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.generator.bands, 1.0..=16.0).text("Слои"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.generator.gloss, 0.0..=1.0).text("Глянец"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.generator.detail, 1.0..=7.0)
                            .text("Детализация"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.generator.contrast, 0.5..=2.0)
                            .text("Контраст"),
                    );

                    ui.separator();
                    ui.heading("Цвет");
                    let mut reverse = self.recipe.colors.reverse;
                    if ui.checkbox(&mut reverse, "Инвертировать палитру").changed() {
                        self.recipe.colors.reverse = reverse;
                    }
                    let current = match &self.recipe.colors.palette {
                        PaletteSpec::Name(n) => n.clone(),
                        PaletteSpec::Stops(_) => "custom".to_string(),
                    };
                    egui::ComboBox::from_label("Палитра")
                        .selected_text(current.clone())
                        .show_ui(ui, |ui| {
                            for name in palette::Palette::names() {
                                if ui
                                    .selectable_label(current == name, name)
                                    .clicked()
                                {
                                    self.recipe.colors.palette = PaletteSpec::Name(name.to_string());
                                }
                            }
                        });
                    if let PaletteSpec::Name(name) = &self.recipe.colors.palette {
                        if let Some(p) = palette::Palette::find(name) {
                            ui.horizontal(|ui| {
                                for c in p.stops {
                                    let color = egui::Color32::from_rgb(
                                        ((c >> 16) & 0xff) as u8,
                                        ((c >> 8) & 0xff) as u8,
                                        (c & 0xff) as u8,
                                    );
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(28.0, 18.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(rect, 3.0, color);
                                }
                            });
                        }
                    }

                    ui.separator();
                    ui.heading("Эффекты");
                    ui.add(
                        egui::Slider::new(&mut self.recipe.blur.radius, 0.0..=120.0)
                            .text("Размытие, px"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.noise.amount, 0.0..=0.3).text("Зерно"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.noise.size, 0.5..=4.0).text("Размер зерна"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.post.vignette, 0.0..=1.0).text("Виньетка"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.post.bloom, 0.0..=1.5).text("Свечение"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.post.chromatic, 0.0..=1.0)
                            .text("Аберрация"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.post.saturation, 0.0..=2.0)
                            .text("Насыщенность"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.post.brightness, 0.3..=2.0)
                            .text("Яркость"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.recipe.post.hue_shift, -0.5..=0.5)
                            .text("Сдвиг тона"),
                    );
                    ui.checkbox(&mut self.recipe.post.dither, "Дизеринг (без бандинга)");

                    ui.separator();
                    ui.heading("Вывод");
                    ui.label("Быстрый выбор:");
                    ui.horizontal_wrapped(|ui| {
                        for (w, h) in [
                            (1920u32, 1080u32),
                            (2560, 1440),
                            (3840, 2160),
                            (5120, 2880),
                            (1440, 3440),
                            (1080, 2400),
                        ] {
                            if ui
                                .selectable_label(
                                    self.recipe.output.width == w && self.recipe.output.height == h,
                                    format!("{w}x{h}"),
                                )
                                .clicked()
                            {
                                self.recipe.output.width = w;
                                self.recipe.output.height = h;
                                self.aspect_ratio = w as f32 / h as f32;
                                self.dirty = true;
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.label("Своё разрешение:");
                    ui.horizontal(|ui| {
                        ui.label("Ширина");
                        let resp_w = ui.add(
                            egui::DragValue::new(&mut self.recipe.output.width)
                                .speed(4.0)
                                .range(16..=16384),
                        );
                        ui.label("Высота");
                        let resp_h = ui.add(
                            egui::DragValue::new(&mut self.recipe.output.height)
                                .speed(4.0)
                                .range(16..=16384),
                        );

                        if self.lock_aspect {
                            if resp_w.changed() {
                                let w = self.recipe.output.width as f32;
                                self.recipe.output.height =
                                    (w / self.aspect_ratio).round().clamp(16.0, 16384.0) as u32;
                            } else if resp_h.changed() {
                                let h = self.recipe.output.height as f32;
                                self.recipe.output.width =
                                    (h * self.aspect_ratio).round().clamp(16.0, 16384.0) as u32;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(&mut self.lock_aspect, "Держать пропорции")
                            .changed()
                            && self.lock_aspect
                        {
                            self.aspect_ratio =
                                self.recipe.output.width as f32 / self.recipe.output.height as f32;
                        }
                        if ui.button("Под мой экран").clicked() {
                            let (mw, mh, ppp) = ctx.input(|i| {
                                let vp = i.viewport();
                                let size = vp.monitor_size.unwrap_or(egui::vec2(1920.0, 1080.0));
                                (
                                    size.x,
                                    size.y,
                                    i.viewport().native_pixels_per_point.unwrap_or(1.0),
                                )
                            });
                            let w = (mw * ppp).round().clamp(16.0, 16384.0) as u32;
                            let h = (mh * ppp).round().clamp(16.0, 16384.0) as u32;
                            self.recipe.output.width = w;
                            self.recipe.output.height = h;
                            self.aspect_ratio = w as f32 / h as f32;
                            self.dirty = true;
                            self.status = format!("Разрешение выставлено под экран: {w}x{h}");
                        }
                    });
                    ui.label(
                        egui::RichText::new(format!(
                            "Итог: {}x{} ({:.2} Мпикс)",
                            self.recipe.output.width,
                            self.recipe.output.height,
                            self.recipe.output.width as f32 * self.recipe.output.height as f32
                                / 1_000_000.0
                        ))
                        .small()
                        .weak(),
                    );

                    ui.horizontal(|ui| {
                        ui.label("Качество превью");
                        ui.add(
                            egui::Slider::new(&mut self.preview_width, 320..=1600).text("px"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Папка");
                        let mut text = self.output_dir.display().to_string();
                        if ui.text_edit_singleline(&mut text).changed() {
                            self.output_dir = PathBuf::from(text);
                        }
                    });

                    ui.add_space(8.0);
                    let big = egui::vec2(ui.available_width(), 38.0);
                    if ui
                        .add_sized(big, egui::Button::new("Сохранить в полном размере"))
                        .clicked()
                    {
                        self.export_full();
                    }
                    if ui
                        .add_sized(big, egui::Button::new("Скопировать рецепт в консоль"))
                        .clicked()
                    {
                        if let Ok(toml) = self.recipe.to_toml() {
                            println!("{toml}");
                            self.status = "Рецепт выведен в консоль".into();
                        }
                    }

                    let after = self.recipe.to_toml().unwrap_or_default();
                    if before != after {
                        self.dirty = true;
                    }
                });
            });

        egui::CentralPanel::default_margins().show(root, |ui| {
            if let Some(tex) = &self.texture {
                let avail = ui.available_size();
                let size = tex.size_vec2();
                let scale = (avail.x / size.x).min(avail.y / size.y).min(1.0);
                let draw = size * scale;
                ui.centered_and_justified(|ui| {
                    ui.add(egui::Image::new((tex.id(), draw)).corner_radius(4.0));
                });
            } else {
                ui.centered_and_justified(|ui| ui.label("Нет превью"));
            }
        });

        if self.dirty {
            self.render_preview();
            ctx.request_repaint();
        }
    }
}

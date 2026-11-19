//! Вкладка «Живые обои»: анимация, звук, применение к рабочему столу.

use eframe::egui;

use crate::state::App;
use crate::ui;

pub fn show(ui: &mut egui::Ui, app: &mut App, ctx: &egui::Context) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Анимация");
        ui.horizontal(|ui| {
            let label = if app.animation_running {
                "Пауза"
            } else {
                "Запустить"
            };
            if ui.button(label).clicked() {
                app.animation_running = !app.animation_running;
                app.last_frame = None;
            }
            if ui.button("Сброс времени").clicked() {
                app.anim_time = 0.0;
                app.preview.dirty = true;
            }
            ui.label(format!("{:.1} с", app.anim_time));
        });

        let mut anim_changed = false;
        anim_changed |= ui
            .checkbox(&mut app.recipe.animation.enabled, "Анимировать генератор")
            .changed();
        anim_changed |= ui::slider(ui, &mut app.recipe.animation.speed, 0.0..=3.0, "Скорость");
        if anim_changed {
            app.preview.dirty = true;
        }

        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(format!(
                "Целевых кадров/с: {}",
                app.target_fps()
            ))
            .small()
            .weak(),
        );

        ui.separator();
        ui.heading("Реакция на музыку");
        ui.label(
            egui::RichText::new(
                "Источник — системный звук: подходит любой плеер. Микрофон не используется.",
            )
            .small()
            .weak(),
        );

        ui.horizontal(|ui| {
            let label = if app.live_audio.is_some() {
                "Остановить захват"
            } else {
                "Слушать системный звук"
            };
            if ui.button(label).clicked() {
                app.toggle_audio_capture();
            }
            if let Some(cap) = &app.live_audio {
                ui.label(
                    egui::RichText::new(&cap.device_name)
                        .small()
                        .color(egui::Color32::from_rgb(120, 220, 150)),
                );
            }
        });

        if let Some(err) = &app.audio_error {
            ui.label(
                egui::RichText::new(err)
                    .small()
                    .color(egui::Color32::from_rgb(240, 140, 120)),
            );
        }

        // индикаторы
        let s = app.audio_state;
        ui.add_space(4.0);
        ui::meter(ui, "бас", s.bass, egui::Color32::from_rgb(120, 160, 255));
        ui::meter(ui, "сред.", s.mid, egui::Color32::from_rgb(150, 220, 140));
        ui::meter(ui, "верх.", s.treble, egui::Color32::from_rgb(240, 200, 110));
        ui::meter(ui, "общий", s.level, egui::Color32::from_rgb(200, 160, 240));

        ui.horizontal(|ui| {
            let beat_on = s.beat > 0.35;
            let color = if beat_on {
                egui::Color32::from_rgb(255, 120, 180)
            } else {
                egui::Color32::from_rgb(60, 60, 70)
            };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 6.0, color);
            ui.label(if beat_on { "бит" } else { "…" });
            if s.silence > 0.5 {
                ui.label(egui::RichText::new("тишина").small().weak());
            }
        });

        ui.separator();
        let a = &mut app.recipe.audio;
        let mut changed = false;
        changed |= ui.checkbox(&mut a.enabled, "Включить реакцию").changed();
        changed |= ui::slider(ui, &mut a.bass_speed, 0.0..=1.0, "Бас → скорость");
        changed |= ui::slider(ui, &mut a.beat_flash, 0.0..=1.0, "Вспышка на бит");
        changed |= ui::slider(ui, &mut a.treble_detail, 0.0..=1.0, "Высокие → детали");
        changed |= ui::slider(ui, &mut a.gain, 0.2..=3.0, "Усиление");
        changed |= ui::slider(ui, &mut a.attack, 0.01..=1.0, "Сглаживание (атака)");
        changed |= ui::slider(ui, &mut a.release, 0.01..=1.0, "Сглаживание (спад)");
        changed |= ui.checkbox(&mut a.auto_gain, "Автогромкость (тихий трек слышно)").changed();
        if changed {
            app.preview.dirty = true;
        }

        ui.separator();
        ui.heading("Применить к рабочему столу");
        ui.label(
            egui::RichText::new(
                "Живые обои на рабочий стол устанавливает отдельная служба платформы.\n\
                 Настройки ниже сохраняются в рецепт и используются ею.",
            )
            .small()
            .weak(),
        );

        ui.horizontal(|ui| {
            if ui.button("Сохранить рецепт для обоев").clicked() {
                let dir = directories_config();
                let path = dir.join("live.toml");
                match app.recipe.to_toml().and_then(|s| {
                    std::fs::create_dir_all(&dir)?;
                    std::fs::write(&path, s)?;
                    Ok(())
                }) {
                    Ok(()) => {
                        app.status = format!("Сохранено: {}", path.display());
                    }
                    Err(e) => app.status = format!("Ошибка сохранения: {e}"),
                }
            }
        });

        if let Some(path) = platform_hint() {
            ui.label(egui::RichText::new(path).small().weak());
        }

        // простая «подсказка о командах»
        ui.add_space(4.0);
        egui::CollapsingHeader::new("Команды для установки").show(ui, |ui| {
            ui.label(
                egui::RichText::new(
                    "Linux (X11):   wallgen-live --recipe ~/.config/wallgen/live.toml\n\
                     Linux (Wayland): wallgen-live --recipe ~/.config/wallgen/live.toml\n\
                     Windows:        wallgen-live.exe --recipe %APPDATA%\\wallgen\\live.toml\n\
                     Android:        установите APK и выберите обои в настройках экрана",
                )
                .monospace()
                .small(),
            );
        });

        // перерисовка при анимации
        if app.animation_running {
            ctx.request_repaint();
        }
    });
}

fn directories_config() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        return std::path::PathBuf::from(dir).join("wallgen");
    }
    if let Ok(home) = std::env::var("HOME") {
        return std::path::PathBuf::from(home).join(".config/wallgen");
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        return std::path::PathBuf::from(appdata).join("wallgen");
    }
    std::path::PathBuf::from("wallgen-config")
}

fn platform_hint() -> Option<&'static str> {
    if cfg!(target_os = "linux") {
        Some("Подсказка: для Wayland нужен wlroots-композитор (Sway, Hyprland) или KDE Plasma 6.")
    } else if cfg!(windows) {
        Some("Подсказка: Windows 10/11, окно за иконками рабочего стола.")
    } else {
        None
    }
}

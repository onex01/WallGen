//! Вкладка «Живые обои»: анимация, звук, применение к рабочему столу.

use eframe::egui;
use wallgen_live::manage;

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
            egui::RichText::new(format!("Целевых кадров/с: {}", app.target_fps()))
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
        changed |= ui
            .checkbox(&mut a.auto_gain, "Автогромкость (тихий трек слышно)")
            .changed();
        if changed {
            app.preview.dirty = true;
        }

        ui.separator();
        desktop_section(ui, app);

        // перерисовка при анимации
        if app.animation_running {
            ctx.request_repaint();
        }
    });
}

/// Блок «живые обои на рабочем столе»: сохранение рецепта, запуск, автозапуск.
fn desktop_section(ui: &mut egui::Ui, app: &mut App) {
    ui.heading("Рабочий стол");

    let recipe_path = manage::recipe_path();
    let running = manage::running_pid();
    let autostart = manage::autostart_status();

    ui.horizontal(|ui| {
        if ui.button("Сохранить рецепт").clicked() {
            match save_recipe(app) {
                Ok(path) => app.status = format!("Сохранено: {}", path.display()),
                Err(e) => app.status = format!("Ошибка сохранения: {e}"),
            }
        }

        if running.is_some() {
            if ui.button("Остановить обои").clicked() {
                match manage::stop() {
                    Ok(true) => app.status = "Живые обои остановлены".into(),
                    Ok(false) => app.status = "Обои уже не запущены".into(),
                    Err(e) => app.status = format!("Не удалось остановить: {e}"),
                }
            }
        } else if ui.button("Запустить обои").clicked() {
            // сохраняем актуальный рецепт и запускаем отдельный процесс
            let saved = save_recipe(app);
            match saved.and_then(|path| manage::spawn_background(Some(&path))) {
                Ok(pid) => app.status = format!("Живые обои запущены (pid {pid})"),
                Err(e) => app.status = format!("Не удалось запустить: {e}"),
            }
        }
    });

    let mut autostart_on = autostart.enabled;
    if ui
        .checkbox(&mut autostart_on, "Запускать при входе в систему")
        .changed()
    {
        let result = if autostart_on {
            manage::autostart_enable()
        } else {
            manage::autostart_disable()
        };
        match result {
            Ok(s) => {
                app.status = if s.enabled {
                    format!("Автозапуск включён: {}", s.mechanism)
                } else {
                    "Автозапуск выключен".into()
                };
            }
            Err(e) => app.status = format!("Автозапуск: {e}"),
        }
    }

    ui.label(
        egui::RichText::new(if let Some(pid) = running {
            format!("Статус: запущены (pid {pid})")
        } else {
            "Статус: не запущены".to_string()
        })
        .small(),
    );

    ui.label(
        egui::RichText::new(format!("Рецепт: {}", recipe_path.display()))
            .small()
            .weak(),
    );
    ui.label(
        egui::RichText::new(format!("Автозапуск: {}", autostart.mechanism))
            .small()
            .weak(),
    );

    if let Some(path) = platform_hint() {
        ui.label(egui::RichText::new(path).small().weak());
    }

    egui::CollapsingHeader::new("Команды").show(ui, |ui| {
        ui.label(
            egui::RichText::new(
                "wallgen live              запустить в фоне\n\
                 wallgen live --foreground  в текущем терминале\n\
                 wallgen live --stop       остановить\n\
                 wallgen live --status     состояние\n\
                 wallgen autostart enable  автозапуск",
            )
            .monospace()
            .small(),
        );
    });
}

fn save_recipe(app: &App) -> anyhow::Result<std::path::PathBuf> {
    let dir = manage::ensure_config_dir()?;
    let path = dir.join("live.toml");
    let text = app.recipe.to_toml()?;
    std::fs::write(&path, text)?;
    Ok(path)
}

fn platform_hint() -> Option<&'static str> {
    if cfg!(target_os = "linux") {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            Some(
                "Wayland: нужен композитор с layer-shell (KDE Plasma, Sway, Hyprland).\n\
                 GNOME живые обои не поддерживает — используйте сессию X11.",
            )
        } else {
            Some("X11: окно помечается как рабочий стол и лежит под иконками.")
        }
    } else if cfg!(windows) {
        Some("Windows 10/11: окно за иконками рабочего стола (WorkerW).")
    } else {
        None
    }
}

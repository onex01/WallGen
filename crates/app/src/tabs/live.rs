//! Вкладка «Живые обои»: анимация, звук, применение к рабочему столу.

use wallgen_core::i18n::{tr, trf};
use eframe::egui;
use wallgen_live::manage;

use crate::state::App;
use crate::ui;

pub fn show(ui: &mut egui::Ui, app: &mut App, ctx: &egui::Context) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.heading(tr("Анимация"));
        ui.horizontal(|ui| {
            let label = if app.animation_running {
                tr("Пауза")
            } else {
                tr("Запустить")
            };
            if ui.button(label).clicked() {
                app.animation_running = !app.animation_running;
                app.last_frame = None;
            }
            if ui.button(tr("Сброс времени")).clicked() {
                app.anim_time = 0.0;
                app.preview.dirty = true;
            }
            ui.label(format!("{:.1} с", app.anim_time));
        });

        let mut anim_changed = false;
        anim_changed |= ui
            .checkbox(&mut app.recipe.animation.enabled, tr("Анимировать генератор"))
            .changed();
        anim_changed |= ui::slider(ui, &mut app.recipe.animation.speed, 0.0..=3.0, tr("Скорость"));
        if anim_changed {
            app.preview.dirty = true;
        }

        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(trf("Целевых кадров/с: {}", &[("", app.target_fps().to_string())]))
                .small()
                .weak(),
        );

        ui.separator();
        ui.heading(tr("Реакция на музыку"));
        ui.label(
            egui::RichText::new(
                tr("Источник — системный звук: подходит любой плеер. Микрофон не используется."),
            )
            .small()
            .weak(),
        );

        ui.horizontal(|ui| {
            let label = if app.live_audio.is_some() {
                tr("Остановить захват")
            } else {
                tr("Слушать системный звук")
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
        ui::meter(ui, tr("бас"), s.bass, egui::Color32::from_rgb(120, 160, 255));
        ui::meter(ui, tr("сред."), s.mid, egui::Color32::from_rgb(150, 220, 140));
        ui::meter(ui, tr("верх."), s.treble, egui::Color32::from_rgb(240, 200, 110));
        ui::meter(ui, tr("общий"), s.level, egui::Color32::from_rgb(200, 160, 240));

        ui.horizontal(|ui| {
            let beat_on = s.beat > 0.35;
            let color = if beat_on {
                egui::Color32::from_rgb(255, 120, 180)
            } else {
                egui::Color32::from_rgb(60, 60, 70)
            };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 6.0, color);
            ui.label(if beat_on { tr("бит") } else { "…" });
            if s.silence > 0.5 {
                ui.label(egui::RichText::new(tr("тишина")).small().weak());
            }
        });

        ui.separator();
        let a = &mut app.recipe.audio;
        let mut changed = false;
        changed |= ui.checkbox(&mut a.enabled, tr("Включить реакцию")).changed();
        changed |= ui::slider(ui, &mut a.bass_speed, 0.0..=1.0, tr("Бас → скорость"));
        changed |= ui::slider(ui, &mut a.beat_flash, 0.0..=1.0, tr("Вспышка на бит"));
        changed |= ui::slider(ui, &mut a.treble_detail, 0.0..=1.0, tr("Высокие → детали"));
        changed |= ui::slider(ui, &mut a.gain, 0.2..=3.0, tr("Усиление"));
        changed |= ui::slider(ui, &mut a.attack, 0.01..=1.0, tr("Сглаживание (атака)"));
        changed |= ui::slider(ui, &mut a.release, 0.01..=1.0, tr("Сглаживание (спад)"));
        changed |= ui
            .checkbox(&mut a.auto_gain, tr("Автогромкость (тихий трек слышно)"))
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
    ui.heading(tr("Рабочий стол"));

    let recipe_path = manage::recipe_path();
    let (running, autostart) = app
        .live_status
        .clone()
        .unwrap_or_else(|| (None, manage::AutostartStatus {
            enabled: false,
            mechanism: tr("Проверка статуса…").into(),
            location: None,
        }));

    ui.horizontal(|ui| {
        if ui.button(tr("Сохранить рецепт")).clicked() {
            match save_recipe(app) {
                Ok(path) => app.status = trf("Сохранено: {}", &[("", path.display().to_string())]),
                Err(e) => app.status = trf("Ошибка сохранения: {e}", &[("e", e.to_string())]),
            }
        }

        if running.is_some() {
            if ui.button(tr("Остановить обои")).clicked() {
                match manage::stop() {
                    Ok(true) => app.status = tr("Живые обои остановлены").into(),
                    Ok(false) => app.status = tr("Обои уже не запущены").into(),
                    Err(e) => app.status = trf("Не удалось остановить: {e}", &[("e", e.to_string())]),
                }
            }
        } else if ui.button(tr("Запустить обои")).clicked() {
            // сохраняем актуальный рецепт и запускаем отдельный процесс
            let saved = save_recipe(app);
            match saved.and_then(|path| manage::spawn_background(Some(&path))) {
                Ok(pid) => app.status = trf("Живые обои запущены (pid {pid})", &[("pid", pid.to_string())]),
                Err(e) => app.status = trf("Не удалось запустить: {e}", &[("e", e.to_string())]),
            }
        }
    });

    let mut autostart_on = autostart.enabled;
    if ui
        .checkbox(&mut autostart_on, tr("Запускать при входе в систему"))
        .changed()
    {
        let result = if autostart_on {
            manage::autostart_enable()
        } else {
            manage::autostart_disable()
        };
        match result {
            Ok(s) => {
                if let Some((_, cached)) = &mut app.live_status {
                    *cached = s.clone();
                }
                app.status = if s.enabled {
                    trf("Автозапуск включён: {}", &[("", s.mechanism)])
                } else {
                    tr("Автозапуск выключен").into()
                };
            }
            Err(e) => app.status = trf("Автозапуск: {e}", &[("e", e.to_string())]),
        }
    }

    ui.label(
        egui::RichText::new(if let Some(pid) = running {
            trf("Статус: запущены (pid {pid})", &[("pid", pid.to_string())])
        } else {
            tr("Статус: не запущены").to_string()
        })
        .small(),
    );

    ui.label(
        egui::RichText::new(trf("Рецепт: {}", &[("", recipe_path.display().to_string())]))
            .small()
            .weak(),
    );
    ui.label(
        egui::RichText::new(trf("Автозапуск: {}", &[("", autostart.mechanism)]))
            .small()
            .weak(),
    );

    if let Some(path) = platform_hint() {
        ui.label(egui::RichText::new(path).small().weak());
    }

    egui::CollapsingHeader::new(tr("Команды")).show(ui, |ui| {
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

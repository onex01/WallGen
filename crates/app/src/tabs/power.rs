//! Вкладка «Энергосбережение»: FPS, правила поведения.

use wallgen_core::i18n::{tr, trf};
use eframe::egui;
use wallgen_core::recipe::{PowerAction, PowerCondition, PowerRule};

use crate::state::App;

/// Пары «условие → подпись». Не `const`: подпись зависит от языка.
fn conditions() -> [(PowerCondition, &'static str); 8] {
    [
    (PowerCondition::FullscreenApp, tr("Приложение на весь экран")),
    (PowerCondition::OnBattery, tr("На батарее")),
    (PowerCondition::ScreenOff, tr("Экран выключен")),
    (PowerCondition::Locked, tr("Сессия заблокирована")),
    (PowerCondition::Hidden, tr("Окно обоев скрыто")),
    (PowerCondition::Idle, tr("Нет ввода N секунд")),
    (PowerCondition::Silence, tr("Тишина N секунд")),
    (PowerCondition::Occluded, tr("Окно перекрыто")),
    ]
}

fn actions() -> [(u8, &'static str); 4] {
    [
    (0, tr("Пауза")),
    (1, tr("Энергосбережение")),
    (2, tr("Задать FPS")),
    (3, tr("Снизить разрешение")),
    ]
}

fn condition_label(c: PowerCondition) -> &'static str {
    conditions()
        .into_iter()
        .find(|(x, _)| *x == c)
        .map(|(_, l)| l)
        .unwrap_or("?")
}

fn action_label(a: &PowerAction) -> String {
    match a {
        PowerAction::Pause => tr("Пауза").into(),
        PowerAction::Throttle => tr("Энергосбережение").into(),
        PowerAction::SetFps(v) => format!("FPX {v}"),
        PowerAction::ReduceResolution => tr("Низкое разрешение").into(),
    }
}

pub fn show(ui: &mut egui::Ui, app: &mut App, _ctx: &egui::Context) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.heading(tr("Энергосбережение"));
        ui.label(
            egui::RichText::new(
                tr("Правила применяются по порядку: первое сработавшее задаёт режим."),
            )
            .small()
            .weak(),
        );

        ui.separator();
        let p = &mut app.recipe.power;
        ui.horizontal(|ui| {
            ui.label(tr("Активный режим, FPS"));
            ui.add(egui::DragValue::new(&mut p.fps_active).range(1..=240));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Энергосбережение, FPS"));
            ui.add(egui::DragValue::new(&mut p.fps_powersave).range(1..=240));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Диапазон"));
            ui.add(egui::DragValue::new(&mut p.fps_min).range(1..=240));
            ui.label("—");
            ui.add(egui::DragValue::new(&mut p.fps_max).range(1..=240));
        });
        ui.checkbox(&mut p.adaptive_resolution, tr("Снижать разрешение при просадке"));

        ui.separator();
        ui.heading(tr("Правила"));

        let mut remove: Option<usize> = None;
        let mut changed = false;

        for (i, rule) in app.recipe.power.rules.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("cond", i))
                    .selected_text(condition_label(rule.when.clone()))
                    .width(230.0)
                    .show_ui(ui, |ui| {
                        for (c, label) in conditions() {
                            if ui
                                .selectable_label(rule.when == c, label)
                                .clicked()
                            {
                                rule.when = c.clone();
                                changed = true;
                            }
                        }
                    });

                // секунды нужны только для Idle/Silence
                if matches!(rule.when, PowerCondition::Idle | PowerCondition::Silence) {
                    ui.add(
                        egui::DragValue::new(&mut rule.secs)
                            .speed(1.0)
                            .range(0.0..=3600.0)
                            .suffix(" с"),
                    );
                }

                let current = match rule.action {
                    PowerAction::Pause => 0u8,
                    PowerAction::Throttle => 1,
                    PowerAction::SetFps(_) => 2,
                    PowerAction::ReduceResolution => 3,
                };
                egui::ComboBox::from_id_salt(("act", i))
                    .selected_text(action_label(&rule.action))
                    .width(170.0)
                    .show_ui(ui, |ui| {
                        for (code, label) in actions() {
                            if ui.selectable_label(current == code, label).clicked() {
                                rule.action = match code {
                                    0 => PowerAction::Pause,
                                    1 => PowerAction::Throttle,
                                    2 => PowerAction::SetFps(
                                        app.recipe.power.fps_powersave.min(60),
                                    ),
                                    _ => PowerAction::ReduceResolution,
                                };
                                changed = true;
                            }
                        }
                    });

                if let PowerAction::SetFps(v) = &mut rule.action {
                    ui.add(egui::DragValue::new(v).range(1..=240));
                }

                if ui.small_button("✕").clicked() {
                    remove = Some(i);
                }
            });
        }

        if let Some(i) = remove {
            app.recipe.power.rules.remove(i);
            changed = true;
        }

        if ui.button("+ Добавить правило").clicked() {
            app.recipe.power.rules.push(PowerRule::default());
            changed = true;
        }

        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(tr("Вернуть стандартные правила")).clicked() {
                app.recipe.power.rules = wallgen_core::recipe::Power::default().rules;
                changed = true;
            }
        });

        if changed {
            app.preview.dirty = true;
        }

        ui.separator();
        ui.label(
            egui::RichText::new(trf(
                "Сейчас: {} кадров/с",
                &[("", app.target_fps().to_string())],
            ))
            .small()
            .weak(),
        );
    });
}

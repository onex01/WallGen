//! Вкладка «Энергосбережение»: FPS, правила поведения.

use eframe::egui;
use wallgen_core::recipe::{PowerAction, PowerCondition, PowerRule};

use crate::state::App;

const CONDITIONS: &[(PowerCondition, &str)] = &[
    (PowerCondition::FullscreenApp, "Приложение на весь экран"),
    (PowerCondition::OnBattery, "На батарее"),
    (PowerCondition::ScreenOff, "Экран выключен"),
    (PowerCondition::Locked, "Сессия заблокирована"),
    (PowerCondition::Hidden, "Окно обоев скрыто"),
    (PowerCondition::Idle, "Нет ввода N секунд"),
    (PowerCondition::Silence, "Тишина N секунд"),
    (PowerCondition::Occluded, "Окно перекрыто"),
];

const ACTIONS: &[(u8, &str)] = &[
    (0, "Пауза"),
    (1, "Энергосбережение"),
    (2, "Задать FPS"),
    (3, "Снизить разрешение"),
];

fn condition_label(c: PowerCondition) -> &'static str {
    CONDITIONS
        .iter()
        .find(|(x, _)| *x == c)
        .map(|(_, l)| *l)
        .unwrap_or("?")
}

fn action_label(a: &PowerAction) -> String {
    match a {
        PowerAction::Pause => "Пауза".into(),
        PowerAction::Throttle => "Энергосбережение".into(),
        PowerAction::SetFps(v) => format!("FPX {v}"),
        PowerAction::ReduceResolution => "Низкое разрешение".into(),
    }
}

pub fn show(ui: &mut egui::Ui, app: &mut App, _ctx: &egui::Context) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Энергосбережение");
        ui.label(
            egui::RichText::new(
                "Правила применяются по порядку: первое сработавшее задаёт режим.",
            )
            .small()
            .weak(),
        );

        ui.separator();
        let p = &mut app.recipe.power;
        ui.horizontal(|ui| {
            ui.label("Активный режим, FPS");
            ui.add(egui::DragValue::new(&mut p.fps_active).range(1..=240));
        });
        ui.horizontal(|ui| {
            ui.label("Энергосбережение, FPS");
            ui.add(egui::DragValue::new(&mut p.fps_powersave).range(1..=240));
        });
        ui.horizontal(|ui| {
            ui.label("Диапазон");
            ui.add(egui::DragValue::new(&mut p.fps_min).range(1..=240));
            ui.label("—");
            ui.add(egui::DragValue::new(&mut p.fps_max).range(1..=240));
        });
        ui.checkbox(&mut p.adaptive_resolution, "Снижать разрешение при просадке");

        ui.separator();
        ui.heading("Правила");

        let mut remove: Option<usize> = None;
        let mut changed = false;

        for (i, rule) in app.recipe.power.rules.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("cond", i))
                    .selected_text(condition_label(rule.when.clone()))
                    .width(230.0)
                    .show_ui(ui, |ui| {
                        for (c, label) in CONDITIONS {
                            if ui
                                .selectable_label(rule.when == *c, *label)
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
                        for (code, label) in ACTIONS {
                            if ui.selectable_label(current == *code, *label).clicked() {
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
            if ui.button("Вернуть стандартные правила").clicked() {
                app.recipe.power.rules = wallgen_core::recipe::Power::default().rules;
                changed = true;
            }
        });

        if changed {
            app.preview.dirty = true;
        }

        ui.separator();
        ui.label(
            egui::RichText::new(format!(
                "Сейчас: {} кадров/с",
                app.target_fps()
            ))
            .small()
            .weak(),
        );
    });
}

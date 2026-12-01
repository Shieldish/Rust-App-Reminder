use chrono::{DateTime, Duration, Utc};
use egui::{Color32, RichText, Ui};

use crate::database::Database;
use crate::models::{Event, Reminder, Settings};
use crate::services::EventService;

/// Affiche le tableau de bord : prochain événement, compte à rebours,
/// événements du jour, à venir, récemment terminés et compteur de rappels.
pub fn render(
    ui: &mut Ui,
    db: &Database,
    settings: &Settings,
    on_new_event: &mut bool,
) {
    let now = Utc::now();
    let service = EventService::new(db.conn());

    let next_event = service.next_upcoming_event(now).ok().flatten();
    let today_events = service.events_for_day(settings, now).unwrap_or_default();
    let upcoming = service.upcoming_events(now).unwrap_or_default();
    let recent = service
        .recently_finished_events(now, Duration::hours(24))
        .unwrap_or_default();
    let pending_count = service
        .pending_notifications()
        .map(|v| v.len())
        .unwrap_or(0);

    ui.horizontal(|ui| {
        ui.heading("Tableau de bord");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("➕ Nouvel événement").clicked() {
                *on_new_event = true;
            }
            ui.label(
                RichText::new(format!("🔔 {} rappel(s) en attente", pending_count))
                    .color(Color32::LIGHT_BLUE),
            );
        });
    });

    ui.add_space(8.0);

    // Carte : Prochain événement + compte à rebours
    egui::Frame::group(ui.style())
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("PROCHAIN ÉVÉNEMENT").strong().small());
            ui.add_space(4.0);

            match next_event {
                Some(ref ev) => {
                    let reminders = crate::database::EventRepository::new(db.conn())
                        .list_reminders_for_event(ev.id)
                        .unwrap_or_default();
                    render_next_event_card(ui, ev, &reminders, settings, now);
                }
                None => {
                    ui.label("Aucun événement à venir. Créez-en un pour démarrer !");
                }
            }
        });

    ui.add_space(12.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.columns(2, |cols| {
            // Colonne gauche : Aujourd'hui + Récemment terminés
            cols[0].group(|ui| {
                ui.set_width(ui.available_width());
                ui.heading(format!("Aujourd'hui ({})", today_events.len()));
                ui.separator();
                if today_events.is_empty() {
                    ui.label("Aucun événement prévu aujourd'hui.");
                } else {
                    for ev in &today_events {
                        render_compact_event(ui, ev, settings);
                    }
                }
            });

            cols[0].add_space(8.0);

            cols[0].group(|ui| {
                ui.set_width(ui.available_width());
                ui.heading(format!("Récemment terminés ({})", recent.len()));
                ui.separator();
                if recent.is_empty() {
                    ui.label("Aucun événement terminé dans les dernières 24h.");
                } else {
                    for ev in &recent {
                        render_compact_event(ui, ev, settings);
                    }
                }
            });

            // Colonne droite : À venir
            cols[1].group(|ui| {
                ui.set_width(ui.available_width());
                ui.heading(format!("À venir ({})", upcoming.len()));
                ui.separator();
                if upcoming.is_empty() {
                    ui.label("Aucun événement à venir.");
                } else {
                    let mut current_month: Option<String> = None;
                    for ev in upcoming.iter().take(10) {
                        let month_key = settings.format_datetime(ev.starts_at, "%Y-%m");
                        if current_month.as_deref() != Some(month_key.as_str()) {
                            ui.add_space(4.0);
                            ui.label(RichText::new(crate::ui::month_title(&month_key)).strong());
                            current_month = Some(month_key);
                        }
                        render_compact_event(ui, ev, settings);
                    }
                }
            });
        });
    });
}

fn render_next_event_card(
    ui: &mut Ui,
    event: &Event,
    reminders: &[Reminder],
    settings: &Settings,
    now: DateTime<Utc>,
) {
    let remaining = event.starts_at - now;
    let countdown = format_countdown(remaining);
    let date_str = settings.format_datetime(event.starts_at, "%d/%m/%Y à %H:%M");

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(&event.title).size(20.0).strong());
            if !event.description.is_empty() {
                ui.label(RichText::new(&event.description).weak());
            }
            ui.label(format!("📅 {} ({})", date_str, settings.timezone));
            let active_mins: Vec<String> = reminders
                .iter()
                .filter(|r| !r.notified)
                .map(|r| {
                    if r.minutes_before == 0 {
                        "à l'heure".to_string()
                    } else {
                        format!("-{} min", r.minutes_before)
                    }
                })
                .collect();
            ui.label(
                RichText::new(format!(
                    "Rappels configurés ({}): {}",
                    reminders.len(),
                    if active_mins.is_empty() {
                        "aucun restant".to_string()
                    } else {
                        active_mins.join(", ")
                    }
                ))
                .small(),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(countdown)
                    .size(24.0)
                    .strong()
                    .color(Color32::from_rgb(100, 200, 255)),
            );
        });
    });
}

fn render_compact_event(ui: &mut Ui, event: &Event, settings: &Settings) {
    let when = settings.format_datetime(event.starts_at, "%d/%m %H:%M");
    ui.horizontal(|ui| {
        let status = if event.enabled { "●" } else { "○" };
        let color = if event.enabled {
            Color32::LIGHT_GREEN
        } else {
            Color32::GRAY
        };
        ui.label(RichText::new(status).color(color));
        ui.label(RichText::new(when).monospace());
        ui.label(RichText::new(&event.title).strong());
    });
}

fn format_countdown(duration: Duration) -> String {
    let total_secs = duration.num_seconds().max(0);
    let days = total_secs / 86_400;
    let hours = (total_secs % 86_400) / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;

    if days > 0 {
        format!("{}j {:02}h {:02}m {:02}s", days, hours, mins, secs)
    } else {
        format!("{:02}h {:02}m {:02}s", hours, mins, secs)
    }
}

use std::collections::HashSet;

use chrono::Utc;
use egui::{Color32, RichText, Ui};
use uuid::Uuid;

use crate::database::Database;
use crate::models::{Event, Reminder, Settings};
use crate::services::{EventService, IcsService};
use crate::ui::month_title;

/// État du formulaire et des filtres de la vue Événements.
#[derive(Debug)]
pub struct EventsViewState {
    pub editing_id: Option<Uuid>,
    pub show_form: bool,
    pub title: String,
    pub description: String,
    pub start_date: String,
    pub start_time: String,
    pub has_end: bool,
    pub end_date: String,
    pub end_time: String,
    pub enabled: bool,
    pub reminders_csv: String,
    pub search_query: String,
    pub selected_ids: HashSet<Uuid>,
    pub feedback: Option<(String, bool)>,
}

impl EventsViewState {
    pub fn new(settings: &Settings) -> Self {
        let now = Utc::now() + chrono::Duration::hours(1);
        let default_date = settings.format_datetime(now, "%Y-%m-%d");
        let default_time = settings.format_datetime(now, "%H:%M");
        let reminders_csv = format_minutes_csv(&settings.default_reminder_minutes);

        Self {
            editing_id: None,
            show_form: false,
            title: String::new(),
            description: String::new(),
            start_date: default_date.clone(),
            start_time: default_time,
            has_end: false,
            end_date: default_date,
            end_time: "20:00".to_string(),
            enabled: true,
            reminders_csv,
            search_query: String::new(),
            selected_ids: HashSet::new(),
            feedback: None,
        }
    }

    pub fn open_new(&mut self, settings: &Settings) {
        let fresh = Self::new(settings);
        *self = EventsViewState {
            show_form: true,
            search_query: std::mem::take(&mut self.search_query),
            ..fresh
        };
    }

    pub fn open_edit(&mut self, event: &Event, reminders: &[Reminder], settings: &Settings) {
        self.editing_id = Some(event.id);
        self.show_form = true;
        self.title = event.title.clone();
        self.description = event.description.clone();
        self.start_date = settings.format_datetime(event.starts_at, "%Y-%m-%d");
        self.start_time = settings.format_datetime(event.starts_at, "%H:%M");
        if let Some(ends) = event.ends_at {
            self.has_end = true;
            self.end_date = settings.format_datetime(ends, "%Y-%m-%d");
            self.end_time = settings.format_datetime(ends, "%H:%M");
        } else {
            self.has_end = false;
            self.end_date = self.start_date.clone();
            self.end_time = "20:00".to_string();
        }
        self.enabled = event.enabled;
        let mins: Vec<i32> = reminders.iter().map(|r| r.minutes_before).collect();
        self.reminders_csv = format_minutes_csv(&mins);
        self.feedback = None;
    }
}

pub fn render(
    ui: &mut Ui,
    db: &Database,
    settings: &Settings,
    state: &mut EventsViewState,
) {
    ui.horizontal(|ui| {
        ui.heading("Gestion des événements");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("➕ Nouvel événement").clicked() {
                state.open_new(settings);
            }
            if ui.button("📤 Exporter .ics").clicked() {
                let service = EventService::new(db.conn());
                let all_events: Vec<Event> = service
                    .list_events_with_reminders()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(e, _)| e)
                    .collect();

                let to_export: Vec<Event> = if state.selected_ids.is_empty() {
                    all_events
                } else {
                    all_events
                        .into_iter()
                        .filter(|e| state.selected_ids.contains(&e.id))
                        .collect()
                };

                if to_export.is_empty() {
                    state.feedback = Some(("Aucun événement à exporter.".to_string(), true));
                } else if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Calendrier iCalendar", &["ics"])
                    .set_file_name("streamalert.ics")
                    .save_file()
                {
                    match IcsService::export_to_file(&path, &to_export) {
                        Ok(()) => {
                            state.feedback = Some((
                                format!("{} événement(s) exporté(s) vers {:?}", to_export.len(), path.file_name().unwrap_or_default()),
                                false,
                            ));
                        }
                        Err(e) => {
                            state.feedback = Some((format!("Erreur d'export : {}", e), true));
                        }
                    }
                }
            }
            if ui.button("📥 Importer .ics").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Calendrier iCalendar", &["ics"])
                    .pick_file()
            {
                match IcsService::import_from_file(db.conn(), &path, settings) {
                    Ok(report) => {
                        state.feedback = Some((
                            format!(
                                "Import terminé : {} importé(s), {} doublon(s) ignoré(s).",
                                report.imported, report.skipped_duplicates
                            ),
                            false,
                        ));
                    }
                    Err(e) => {
                        state.feedback = Some((format!("Erreur d'import : {}", e), true));
                    }
                }
            }
        });
    });

    if let Some((ref msg, is_err)) = state.feedback {
        let color = if is_err {
            Color32::LIGHT_RED
        } else {
            Color32::LIGHT_GREEN
        };
        ui.label(RichText::new(msg).color(color));
    }

    ui.add_space(6.0);

    if state.show_form {
        render_form(ui, db, settings, state);
        ui.add_space(10.0);
    }

    ui.horizontal(|ui| {
        ui.label("Rechercher :");
        ui.text_edit_singleline(&mut state.search_query);
        if !state.search_query.is_empty() && ui.button("✖").clicked() {
            state.search_query.clear();
        }
    });

    ui.separator();

    let service = EventService::new(db.conn());
    let items = service.list_events_with_reminders().unwrap_or_default();
    let query = state.search_query.trim().to_lowercase();

    let mut delete_id: Option<Uuid> = None;
    let mut toggle_action: Option<(Uuid, bool)> = None;
    let mut edit_target: Option<(Event, Vec<Reminder>)> = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        let filtered: Vec<_> = items
            .into_iter()
            .filter(|(ev, _)| {
                query.is_empty()
                    || ev.title.to_lowercase().contains(&query)
                    || ev.description.to_lowercase().contains(&query)
            })
            .collect();

        if filtered.is_empty() {
            ui.label("Aucun événement trouvé.");
            return;
        }

        let mut current_month: Option<String> = None;
        for (ev, reminders) in filtered {
            let month_key = settings.format_datetime(ev.starts_at, "%Y-%m");
            if current_month.as_deref() != Some(&month_key) {
                ui.add_space(6.0);
                ui.heading(month_title(&month_key));
                ui.separator();
                current_month = Some(month_key);
            }

            egui::Frame::group(ui.style())
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let mut selected = state.selected_ids.contains(&ev.id);
                        if ui.checkbox(&mut selected, "").on_hover_text("Sélectionner pour l'export").changed() {
                            if selected {
                                state.selected_ids.insert(ev.id);
                            } else {
                                state.selected_ids.remove(&ev.id);
                            }
                        }

                        let mut enabled = ev.enabled;
                        if ui.checkbox(&mut enabled, "").on_hover_text("Activer / désactiver").changed() {
                            toggle_action = Some((ev.id, enabled));
                        }

                        ui.vertical(|ui| {
                            let title_text = if ev.enabled {
                                RichText::new(&ev.title).strong().size(15.0)
                            } else {
                                RichText::new(&ev.title).strikethrough().weak().size(15.0)
                            };
                            ui.label(title_text);

                            let start_str = settings.format_datetime(ev.starts_at, "%d/%m/%Y %H:%M");
                            let end_str = ev
                                .ends_at
                                .map(|e| format!(" → {}", settings.format_datetime(e, "%d/%m/%Y %H:%M")))
                                .unwrap_or_default();
                            ui.label(format!("🕒 {}{} ({})", start_str, end_str, settings.timezone));

                            if !ev.description.is_empty() {
                                ui.label(RichText::new(&ev.description).weak());
                            }

                            let rem_desc: Vec<String> = reminders
                                .iter()
                                .map(|r| {
                                    let mark = if r.notified { "✓" } else { "⏰" };
                                    if r.minutes_before == 0 {
                                        format!("{} 0m", mark)
                                    } else {
                                        format!("{} -{}m", mark, r.minutes_before)
                                    }
                                })
                                .collect();
                            ui.label(
                                RichText::new(format!("Rappels : {}", rem_desc.join("  ")))
                                    .small(),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("🗑 Supprimer").clicked() {
                                delete_id = Some(ev.id);
                            }
                            if ui.button("✏ Modifier").clicked() {
                                edit_target = Some((ev.clone(), reminders.clone()));
                            }
                        });
                    });
                });
            ui.add_space(4.0);
        }
    });

    if let Some((id, enabled)) = toggle_action {
        match service.set_event_enabled(id, enabled) {
            Ok(_) => state.feedback = None,
            Err(e) => state.feedback = Some((format!("Erreur : {}", e), true)),
        }
    }
    if let Some(id) = delete_id {
        match service.delete_event(id) {
            Ok(_) => {
                if state.editing_id == Some(id) {
                    state.show_form = false;
                    state.editing_id = None;
                }
                state.feedback = Some(("Événement supprimé.".to_string(), false));
            }
            Err(e) => state.feedback = Some((format!("Erreur de suppression : {}", e), true)),
        }
    }
    if let Some((ev, rems)) = edit_target {
        state.open_edit(&ev, &rems, settings);
    }
}

fn render_form(
    ui: &mut Ui,
    db: &Database,
    settings: &Settings,
    state: &mut EventsViewState,
) {
    egui::Frame::group(ui.style())
        .inner_margin(12.0)
        .show(ui, |ui| {
            let heading = if state.editing_id.is_some() {
                "Modifier l'événement"
            } else {
                "Nouvel événement"
            };
            ui.label(RichText::new(heading).strong().size(16.0));
            ui.separator();

            egui::Grid::new("event_form_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Titre :");
                    ui.text_edit_singleline(&mut state.title);
                    ui.end_row();

                    ui.label("Description :");
                    ui.text_edit_multiline(&mut state.description);
                    ui.end_row();

                    ui.label(format!("Début ({}) :", settings.timezone));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.start_date)
                                .desired_width(100.0)
                                .hint_text("YYYY-MM-DD"),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.start_time)
                                .desired_width(70.0)
                                .hint_text("HH:MM"),
                        );
                    });
                    ui.end_row();

                    ui.label("Fin (optionnelle) :");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut state.has_end, "Activer");
                        if state.has_end {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.end_date)
                                    .desired_width(100.0)
                                    .hint_text("YYYY-MM-DD"),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut state.end_time)
                                    .desired_width(70.0)
                                    .hint_text("HH:MM"),
                            );
                        }
                    });
                    ui.end_row();

                    ui.label("Rappels (minutes avant, séparés par virgule) :");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.reminders_csv)
                            .hint_text("15, 10, 5, 0"),
                    );
                    ui.end_row();

                    ui.label("État :");
                    ui.checkbox(&mut state.enabled, "Événement actif");
                    ui.end_row();
                });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("💾 Enregistrer").clicked() {
                    match save_form(db, settings, state) {
                        Ok(msg) => {
                            state.show_form = false;
                            state.editing_id = None;
                            state.feedback = Some((msg, false));
                        }
                        Err(err) => {
                            state.feedback = Some((err.to_string(), true));
                        }
                    }
                }
                if ui.button("Annuler").clicked() {
                    state.show_form = false;
                    state.editing_id = None;
                    state.feedback = None;
                }
            });
        });
}

fn save_form(db: &Database, settings: &Settings, state: &EventsViewState) -> anyhow::Result<String> {
    let starts_at =
        EventService::parse_local_datetime(settings, &state.start_date, &state.start_time)?;
    let ends_at = if state.has_end {
        Some(EventService::parse_local_datetime(
            settings,
            &state.end_date,
            &state.end_time,
        )?)
    } else {
        None
    };

    let minutes = parse_minutes_csv(&state.reminders_csv)?;
    let service = EventService::new(db.conn());

    if let Some(id) = state.editing_id {
        service.update_event(
            id,
            &state.title,
            &state.description,
            starts_at,
            ends_at,
            state.enabled,
            Some(&minutes),
        )?;
        Ok("Événement mis à jour.".to_string())
    } else {
        let ev = service.create_event(
            &state.title,
            &state.description,
            starts_at,
            ends_at,
            Some(&minutes),
            settings,
        )?;
        if !state.enabled {
            service.set_event_enabled(ev.id, false)?;
        }
        Ok("Événement créé.".to_string())
    }
}

pub fn parse_minutes_csv(csv: &str) -> anyhow::Result<Vec<i32>> {
    let mut out = Vec::new();
    for part in csv.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let val: i32 = trimmed.parse().map_err(|_| {
            anyhow::anyhow!("Délai de rappel invalide: '{}' (entier attendu)", trimmed)
        })?;
        out.push(val);
    }
    Ok(out)
}

pub fn format_minutes_csv(minutes: &[i32]) -> String {
    minutes
        .iter()
        .map(|m| m.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

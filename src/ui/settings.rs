use egui::{Color32, RichText, Ui};

use crate::config::AppPaths;
use crate::database::{Database, EventRepository, SettingsRepository};
use crate::models::{MissedReminderPolicy, Settings, Theme};
use crate::notifications::WindowsToastNotifier;

use super::events::{format_minutes_csv, parse_minutes_csv};

/// État éditable de la vue Paramètres.
#[derive(Debug)]
pub struct SettingsViewState {
    pub autostart: bool,
    pub notifications_enabled: bool,
    pub theme: Theme,
    pub timezone: String,
    pub default_reminders_csv: String,
    pub missed_policy: MissedReminderPolicy,
    pub feedback: Option<(String, bool)>,
}

impl SettingsViewState {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            autostart: settings.autostart,
            notifications_enabled: settings.notifications_enabled,
            theme: settings.theme,
            timezone: settings.timezone.clone(),
            default_reminders_csv: format_minutes_csv(&settings.default_reminder_minutes),
            missed_policy: settings.missed_reminder_policy,
            feedback: None,
        }
    }
}

pub fn render(
    ui: &mut Ui,
    paths: &AppPaths,
    db: &Database,
    settings: &mut Settings,
    notifier: &WindowsToastNotifier,
    state: &mut SettingsViewState,
) {
    ui.heading("Paramètres");
    ui.add_space(6.0);

    if let Some((ref msg, is_err)) = state.feedback {
        let color = if is_err {
            Color32::LIGHT_RED
        } else {
            Color32::LIGHT_GREEN
        };
        ui.label(RichText::new(msg).color(color));
    }

    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::group(ui.style())
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::Grid::new("settings_grid")
                    .num_columns(2)
                    .spacing([16.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Notifications :");
                        ui.checkbox(&mut state.notifications_enabled, "Activer les notifications Windows");
                        ui.end_row();

                        ui.label("Démarrage automatique :");
                        ui.checkbox(
                            &mut state.autostart,
                            "Lancer StreamAlert au démarrage de Windows",
                        );
                        ui.end_row();

                        ui.label("Thème :");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut state.theme, Theme::System, "Système");
                            ui.selectable_value(&mut state.theme, Theme::Dark, "Sombre");
                            ui.selectable_value(&mut state.theme, Theme::Light, "Clair");
                        });
                        ui.end_row();

                        ui.label("Fuseau horaire (IANA) :");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.timezone)
                                    .desired_width(180.0),
                            );
                            if ui.button("Lomé (UTC+0)").clicked() {
                                state.timezone = "Africa/Lome".to_string();
                            }
                            if ui.button("Local système").clicked() {
                                state.timezone = "local".to_string();
                            }
                        });
                        ui.end_row();

                        ui.label("Rappels par défaut (min) :");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.default_reminders_csv)
                                .desired_width(180.0)
                                .hint_text("15, 10, 5, 0"),
                        );
                        ui.end_row();

                        ui.label("Rappels manqués :");
                        egui::ComboBox::from_id_salt("missed_policy_combo")
                            .selected_text(policy_label(state.missed_policy))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut state.missed_policy,
                                    MissedReminderPolicy::Ignore,
                                    policy_label(MissedReminderPolicy::Ignore),
                                );
                                ui.selectable_value(
                                    &mut state.missed_policy,
                                    MissedReminderPolicy::NotifyLatest,
                                    policy_label(MissedReminderPolicy::NotifyLatest),
                                );
                                ui.selectable_value(
                                    &mut state.missed_policy,
                                    MissedReminderPolicy::NotifyAll,
                                    policy_label(MissedReminderPolicy::NotifyAll),
                                );
                            });
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("💾 Enregistrer les paramètres").clicked() {
                        match apply_and_save(db, settings, state) {
                            Ok(()) => {
                                state.feedback =
                                    Some(("Paramètres enregistrés.".to_string(), false));
                            }
                            Err(e) => {
                                state.feedback = Some((format!("Erreur : {}", e), true));
                            }
                        }
                    }

                    if ui.button("🔔 Tester la notification Windows").clicked() {
                        match notifier.send_test_notification() {
                            Ok(()) => {
                                state.feedback =
                                    Some(("Notification de test envoyée.".to_string(), false));
                            }
                            Err(e) => {
                                state.feedback = Some((format!("Échec du test : {}", e), true));
                            }
                        }
                    }
                });
            });

        ui.add_space(12.0);

        // Historique des notifications envoyées
        egui::Frame::group(ui.style())
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Historique des notifications récentes").strong());
                ui.separator();

                let history = EventRepository::new(db.conn())
                    .list_notification_history(15)
                    .unwrap_or_default();

                if history.is_empty() {
                    ui.label("Aucune notification envoyée pour le moment.");
                } else {
                    for (ev, rem) in history {
                        let sent_at = rem
                            .notified_at
                            .map(|dt| settings.format_datetime(dt, "%d/%m/%Y %H:%M"))
                            .unwrap_or_else(|| "-".to_string());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(sent_at).monospace().small());
                            ui.label(RichText::new(&ev.title).strong());
                            ui.label(
                                RichText::new(format!("(-{} min)", rem.minutes_before)).weak(),
                            );
                        });
                    }
                }
            });

        ui.add_space(12.0);

        egui::Frame::group(ui.style())
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Stockage local").strong());
                ui.separator();
                ui.label(format!("Base SQLite : {}", paths.db_path.display()));
                ui.label(format!("Journaux : {}", paths.log_dir.display()));
            });
    });
}

fn apply_and_save(
    db: &Database,
    settings: &mut Settings,
    state: &SettingsViewState,
) -> anyhow::Result<()> {
    let tz_trimmed = state.timezone.trim();
    if !tz_trimmed.eq_ignore_ascii_case("local") && tz_trimmed.parse::<chrono_tz::Tz>().is_err() {
        anyhow::bail!("Fuseau horaire IANA invalide: '{}'", tz_trimmed);
    }

    let default_mins = parse_minutes_csv(&state.default_reminders_csv)?;
    let normalized = crate::services::EventService::normalize_reminder_minutes(&default_mins)?;

    let updated = Settings {
        autostart: state.autostart,
        notifications_enabled: state.notifications_enabled,
        theme: state.theme,
        timezone: tz_trimmed.to_string(),
        default_reminder_minutes: normalized,
        missed_reminder_policy: state.missed_policy,
    };

    SettingsRepository::new(db.conn()).save(&updated)?;
    crate::platform::set_autostart_enabled(updated.autostart)?;
    *settings = updated;
    Ok(())
}

fn policy_label(policy: MissedReminderPolicy) -> &'static str {
    match policy {
        MissedReminderPolicy::Ignore => "Ignorer les rappels manqués",
        MissedReminderPolicy::NotifyLatest => "Notifier uniquement le dernier",
        MissedReminderPolicy::NotifyAll => "Notifier tous les rappels manqués",
    }
}

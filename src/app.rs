use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use tracing::warn;

use crate::config::AppPaths;
use crate::database::{Database, SettingsRepository};
use crate::models::{Settings, Theme};
use crate::notifications::WindowsToastNotifier;
use crate::platform::{SystemTray, TrayAction};
use crate::ui;
use crate::ui::events::EventsViewState;
use crate::ui::settings::SettingsViewState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Events,
    Settings,
}

/// État principal de l'application desktop StreamAlert.
pub struct StreamAlertApp {
    pub paths: AppPaths,
    pub db: Arc<Mutex<Database>>,
    pub settings: Arc<Mutex<Settings>>,
    pub notifier: Arc<WindowsToastNotifier>,
    pub tray: Option<SystemTray>,
    pub should_quit: bool,
    pub active_tab: NavTab,
    pub events_state: EventsViewState,
    pub settings_state: SettingsViewState,
}

impl StreamAlertApp {
    pub fn new(
        paths: AppPaths,
        db: Arc<Mutex<Database>>,
        settings: Arc<Mutex<Settings>>,
        notifier: Arc<WindowsToastNotifier>,
        tray: Option<SystemTray>,
    ) -> Self {
        let initial_settings = settings
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        Self {
            paths,
            db,
            settings,
            notifier,
            tray,
            should_quit: false,
            active_tab: NavTab::Dashboard,
            events_state: EventsViewState::new(&initial_settings),
            settings_state: SettingsViewState::from_settings(&initial_settings),
        }
    }

    fn restore_window(ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn handle_tray_actions(&mut self, ctx: &egui::Context, current_settings: &mut Settings) {
        let actions = match &self.tray {
            Some(tray) => tray.poll_actions(),
            None => return,
        };

        for action in actions {
            match action {
                TrayAction::OpenWindow => {
                    Self::restore_window(ctx);
                }
                TrayAction::ShowUpcoming => {
                    self.active_tab = NavTab::Dashboard;
                    Self::restore_window(ctx);
                }
                TrayAction::AddEvent => {
                    self.events_state.open_new(current_settings);
                    self.active_tab = NavTab::Events;
                    Self::restore_window(ctx);
                }
                TrayAction::ToggleNotifications => {
                    current_settings.notifications_enabled = !current_settings.notifications_enabled;
                    self.settings_state.notifications_enabled =
                        current_settings.notifications_enabled;
                    if let Some(tray) = &self.tray {
                        tray.set_notifications_enabled(current_settings.notifications_enabled);
                    }
                    if let Ok(mut guard) = self.settings.lock() {
                        *guard = current_settings.clone();
                    }
                    if let Ok(db_guard) = self.db.lock()
                        && let Err(err) = SettingsRepository::new(db_guard.conn()).save(current_settings)
                    {
                        warn!(error = %err, "Impossible de sauvegarder l'état des notifications");
                    }
                }
                TrayAction::Quit => {
                    self.should_quit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}

impl eframe::App for StreamAlertApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Rafraîchissement régulier pour le compte à rebours et les événements du System Tray.
        ctx.request_repaint_after(Duration::from_millis(500));

        // Masquer la fenêtre plutôt que quitter si le System Tray est actif.
        if ctx.input(|i| i.viewport().close_requested()) && !self.should_quit && self.tray.is_some()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        let mut current_settings = self
            .settings
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        self.handle_tray_actions(&ctx, &mut current_settings);

        match current_settings.theme {
            Theme::System => ctx.set_theme(egui::ThemePreference::System),
            Theme::Dark => ctx.set_theme(egui::ThemePreference::Dark),
            Theme::Light => ctx.set_theme(egui::ThemePreference::Light),
        }

        egui::Panel::top("top_nav").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("🔔 StreamAlert");
                ui.separator();
                ui.selectable_value(&mut self.active_tab, NavTab::Dashboard, "Tableau de bord");
                ui.selectable_value(&mut self.active_tab, NavTab::Events, "Événements");
                ui.selectable_value(&mut self.active_tab, NavTab::Settings, "Paramètres");

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let badge = if current_settings.notifications_enabled {
                        "Notifications : ON"
                    } else {
                        "Notifications : PAUSE"
                    };
                    ui.label(badge);
                });
            });
        });

        let mut open_new_event = false;

        egui::CentralPanel::default().show(ui, |ui| {
            let Ok(db_guard) = self.db.lock() else {
                ui.label("Erreur interne : verrou base de données indisponible.");
                return;
            };

            match self.active_tab {
                NavTab::Dashboard => {
                    ui::dashboard::render(ui, &db_guard, &current_settings, &mut open_new_event);
                }
                NavTab::Events => {
                    ui::events::render(ui, &db_guard, &current_settings, &mut self.events_state);
                }
                NavTab::Settings => {
                    let prev = current_settings.clone();
                    ui::settings::render(
                        ui,
                        &self.paths,
                        &db_guard,
                        &mut current_settings,
                        self.notifier.as_ref(),
                        &mut self.settings_state,
                    );
                    if current_settings != prev {
                        if let Some(tray) = &self.tray {
                            tray.set_notifications_enabled(current_settings.notifications_enabled);
                        }
                        if let Ok(mut guard) = self.settings.lock() {
                            *guard = current_settings;
                        }
                    }
                }
            }
        });

        if open_new_event {
            let s = self
                .settings
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            self.events_state.open_new(&s);
            self.active_tab = NavTab::Events;
        }
    }
}

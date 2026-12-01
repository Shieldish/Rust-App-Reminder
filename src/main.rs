mod app;
mod config;
mod database;
mod models;
mod notifications;
mod platform;
mod scheduler;
mod services;
mod ui;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use eframe::egui;
use tokio::sync::watch;
use tracing::info;

use app::StreamAlertApp;
use config::{AppPaths, init_logging};
use database::{Database, SettingsRepository};
use notifications::WindowsToastNotifier;
use scheduler::ReminderScheduler;

fn main() -> Result<()> {
    init_logging();

    let paths = AppPaths::resolve()?;
    let db = Database::open(&paths.db_path)?;
    let initial_settings = SettingsRepository::new(db.conn()).load()?;

    info!(
        data_dir = ?paths.data_dir,
        db_path = ?paths.db_path,
        timezone = %initial_settings.timezone,
        notifications_enabled = initial_settings.notifications_enabled,
        "StreamAlert initialisé"
    );

    let db = Arc::new(Mutex::new(db));
    let settings = Arc::new(Mutex::new(initial_settings));
    let notifier = Arc::new(WindowsToastNotifier::new(Arc::clone(&settings)));

    // Runtime Tokio dédié au ReminderScheduler en arrière-plan
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let scheduler_handle = runtime.spawn(ReminderScheduler::run_loop(
        Arc::clone(&db),
        Arc::clone(&settings),
        Arc::clone(&notifier) as Arc<dyn scheduler::Notifier>,
        Duration::from_secs(15),
        shutdown_rx,
    ));

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("StreamAlert")
            .with_inner_size([920.0, 620.0])
            .with_min_inner_size([680.0, 480.0]),
        ..Default::default()
    };

    let app_paths = paths.clone();
    let app_db = Arc::clone(&db);
    let app_settings = Arc::clone(&settings);
    let app_notifier = Arc::clone(&notifier);

    let ui_result = eframe::run_native(
        "StreamAlert",
        native_options,
        Box::new(move |_cc| {
            Ok(Box::new(StreamAlertApp::new(
                app_paths,
                app_db,
                app_settings,
                app_notifier,
            )))
        }),
    );

    let _ = shutdown_tx.send(true);
    runtime.block_on(async {
        let _ = scheduler_handle.await;
    });

    if let Err(err) = ui_result {
        anyhow::bail!("Erreur de l'interface graphique eframe: {}", err);
    }

    Ok(())
}

mod app;
mod config;
mod database;
mod models;
mod notifications;
mod platform;
mod scheduler;
mod services;
mod ui;

use anyhow::Result;
use tracing::info;

use app::StreamAlertApp;
use config::{AppPaths, init_logging};
use database::{Database, SettingsRepository};

fn main() -> Result<()> {
    init_logging();

    let paths = AppPaths::resolve()?;
    let db = Database::open(&paths.db_path)?;
    let settings = SettingsRepository::new(db.conn()).load()?;
    let app = StreamAlertApp::new(paths, settings);

    info!(
        data_dir = ?app.paths.data_dir,
        db_path = ?app.paths.db_path,
        notifications_enabled = app.settings.notifications_enabled,
        "StreamAlert initialisé"
    );

    Ok(())
}

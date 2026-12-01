mod app;
mod config;
mod database;
mod models;
mod notifications;
mod platform;
mod scheduler;
mod ui;

use anyhow::Result;
use tracing::info;

use app::StreamAlertApp;
use config::{AppPaths, init_logging};
use models::Settings;

fn main() -> Result<()> {
    init_logging();

    let paths = AppPaths::resolve()?;
    let settings = Settings::default();
    let app = StreamAlertApp::new(paths, settings);

    info!(
        data_dir = ?app.paths.data_dir,
        db_path = ?app.paths.db_path,
        "StreamAlert initialisé"
    );

    Ok(())
}

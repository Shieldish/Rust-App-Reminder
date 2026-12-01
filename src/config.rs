use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use tracing::Level;

pub const APP_NAME: &str = "StreamAlert";
pub const DB_FILE_NAME: &str = "streamalert.db";

/// Chemins principaux utilisés par StreamAlert sur le système local.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    /// Résout les répertoires applicatifs (`%LOCALAPPDATA%\StreamAlert` sous Windows)
    /// et s'assure que les dossiers nécessaires existent.
    pub fn resolve() -> Result<Self> {
        let base_dir = dirs::data_local_dir()
            .context("Impossible de déterminer le répertoire de données local (LOCALAPPDATA)")?;
        let data_dir = base_dir.join(APP_NAME);
        let log_dir = data_dir.join("logs");
        let db_path = data_dir.join(DB_FILE_NAME);

        fs::create_dir_all(&data_dir).with_context(|| {
            format!("Impossible de créer le dossier applicatif {:?}", data_dir)
        })?;
        fs::create_dir_all(&log_dir).with_context(|| {
            format!("Impossible de créer le dossier de journaux {:?}", log_dir)
        })?;

        Ok(Self {
            data_dir,
            db_path,
            log_dir,
        })
    }
}

/// Initialise la journalisation structurée avec `tracing`.
pub fn init_logging() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(Level::INFO)
        .with_target(true)
        .try_init();
}

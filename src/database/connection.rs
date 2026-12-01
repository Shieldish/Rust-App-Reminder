use std::path::Path;

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::Connection;
use tracing::info;

const MIGRATION_001: &str = include_str!("../../migrations/001_initial.sql");

/// Ouvre une connexion SQLite sur disque (ou en mémoire pour les tests)
/// et applique les migrations en attente.
pub struct Database {
    conn: Connection,
}

impl Database {
    /// Ouvre ou crée la base de données SQLite au chemin donné.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("Impossible d'ouvrir la base SQLite {:?}", path))?;
        let db = Self { conn };
        db.configure()?;
        db.migrate()?;
        Ok(db)
    }

    /// Ouvre une base de données SQLite en mémoire (utile pour les tests unitaires).
    #[allow(dead_code)]
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()
            .context("Impossible d'ouvrir une base SQLite en mémoire")?;
        let db = Self { conn };
        db.configure()?;
        db.migrate()?;
        Ok(db)
    }

    /// Retourne une référence vers la connexion SQLite sous-jacente.
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    fn configure(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "PRAGMA foreign_keys = ON;
                 PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL;",
            )
            .context("Échec de la configuration des PRAGMA SQLite")?;
        Ok(())
    }

    fn migrate(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS schema_migrations (
                    version INTEGER PRIMARY KEY,
                    applied_at INTEGER NOT NULL
                );",
            )
            .context("Impossible d'initialiser la table schema_migrations")?;

        let applied: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 1)",
                [],
                |row| row.get(0),
            )
            .context("Impossible de vérifier l'état de la migration 001")?;

        if !applied {
            self.conn
                .execute_batch(MIGRATION_001)
                .context("Échec de l'application de la migration 001_initial.sql")?;

            self.conn
                .execute(
                    "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                    rusqlite::params![1_i64, Utc::now().timestamp()],
                )
                .context("Impossible d'enregistrer la migration 001")?;

            info!("Migration SQLite 001 appliquée avec succès");
        }

        Ok(())
    }
}

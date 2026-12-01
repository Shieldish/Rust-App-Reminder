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

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::database::{EventRepository, SettingsRepository};
    use crate::models::{MissedReminderPolicy, Settings, Theme};
    use crate::scheduler::{DEFAULT_GRACE_WINDOW_SECS, NotificationPayload, Notifier, ReminderScheduler};
    use crate::services::EventService;

    #[derive(Default)]
    struct CountingNotifier(std::sync::atomic::AtomicUsize);

    impl Notifier for CountingNotifier {
        fn notify(&self, _payload: &NotificationPayload) -> Result<()> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    #[test]
    fn persistence_and_scheduler_state_survive_disk_restart() {
        let temp_dir = std::env::temp_dir().join(format!("streamalert_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("test.db");

        let event_id;
        let starts;

        // Session 1 : création, sauvegarde paramètres, premier rappel envoyé
        {
            let db = Database::open(&db_path).unwrap();
            let settings = Settings {
                theme: Theme::Dark,
                missed_reminder_policy: MissedReminderPolicy::NotifyLatest,
                ..Settings::default()
            };
            SettingsRepository::new(db.conn()).save(&settings).unwrap();

            starts = EventService::parse_local_datetime(&settings, "2026-12-17", "17:00").unwrap();
            let ev = EventService::new(db.conn())
                .create_event("Test Persistance", "Sur disque", starts, None, Some(&[15, 5]), &settings)
                .unwrap();
            event_id = ev.id;

            let notifier = CountingNotifier::default();
            let report = ReminderScheduler::check_and_dispatch(
                db.conn(),
                &settings,
                &notifier,
                starts - Duration::minutes(15),
                Duration::seconds(DEFAULT_GRACE_WINDOW_SECS),
            )
            .unwrap();
            assert_eq!(report.sent, 1);
            assert_eq!(notifier.0.load(std::sync::atomic::Ordering::SeqCst), 1);
        }

        // Session 2 (redémarrage) : réouverture de la base SQLite sur disque
        {
            let db = Database::open(&db_path).unwrap();
            let settings = SettingsRepository::new(db.conn()).load().unwrap();
            assert_eq!(settings.theme, Theme::Dark);
            assert_eq!(settings.timezone, "Africa/Lome");

            let repo = EventRepository::new(db.conn());
            let loaded = repo.get_by_id(event_id).unwrap().expect("event must persist");
            assert_eq!(loaded.title, "Test Persistance");

            let reminders = repo.list_reminders_for_event(event_id).unwrap();
            assert_eq!(reminders.len(), 2);
            assert!(reminders[0].notified); // 15 min déjà envoyé
            assert!(!reminders[1].notified); // 5 min encore en attente

            // Vérification que le rappel de 15 min n'est pas renvoyé après redémarrage
            let notifier = CountingNotifier::default();
            let report_dup = ReminderScheduler::check_and_dispatch(
                db.conn(),
                &settings,
                &notifier,
                starts - Duration::minutes(14),
                Duration::seconds(DEFAULT_GRACE_WINDOW_SECS),
            )
            .unwrap();
            assert_eq!(report_dup.sent, 0);

            // Le rappel de 5 min se déclenche normalement
            let report_5 = ReminderScheduler::check_and_dispatch(
                db.conn(),
                &settings,
                &notifier,
                starts - Duration::minutes(5),
                Duration::seconds(DEFAULT_GRACE_WINDOW_SECS),
            )
            .unwrap();
            assert_eq!(report_5.sent, 1);
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}


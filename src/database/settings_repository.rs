use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

use crate::models::{MissedReminderPolicy, Settings, Theme};

const KEY_AUTOSTART: &str = "autostart";
const KEY_NOTIFICATIONS_ENABLED: &str = "notifications_enabled";
const KEY_THEME: &str = "theme";
const KEY_TIMEZONE: &str = "timezone";
const KEY_DEFAULT_REMINDER_MINUTES: &str = "default_reminder_minutes";
const KEY_MISSED_REMINDER_POLICY: &str = "missed_reminder_policy";

/// Accès aux données pour les paramètres persistés dans la table `settings`.
pub struct SettingsRepository<'a> {
    conn: &'a Connection,
}

impl<'a> SettingsRepository<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Charge les paramètres depuis SQLite, en utilisant les valeurs par défaut
    /// pour toute clé absente.
    pub fn load(&self) -> Result<Settings> {
        let mut settings = Settings::default();

        if let Some(val) = self.get_raw(KEY_AUTOSTART)? {
            settings.autostart = serde_json::from_str(&val)
                .context("Valeur invalide pour settings.autostart")?;
        }
        if let Some(val) = self.get_raw(KEY_NOTIFICATIONS_ENABLED)? {
            settings.notifications_enabled = serde_json::from_str(&val)
                .context("Valeur invalide pour settings.notifications_enabled")?;
        }
        if let Some(val) = self.get_raw(KEY_THEME)? {
            settings.theme =
                serde_json::from_str::<Theme>(&val).context("Valeur invalide pour settings.theme")?;
        }
        if let Some(val) = self.get_raw(KEY_TIMEZONE)? {
            settings.timezone = serde_json::from_str(&val)
                .context("Valeur invalide pour settings.timezone")?;
        }
        if let Some(val) = self.get_raw(KEY_DEFAULT_REMINDER_MINUTES)? {
            settings.default_reminder_minutes = serde_json::from_str(&val)
                .context("Valeur invalide pour settings.default_reminder_minutes")?;
        }
        if let Some(val) = self.get_raw(KEY_MISSED_REMINDER_POLICY)? {
            settings.missed_reminder_policy =
                serde_json::from_str::<MissedReminderPolicy>(&val)
                    .context("Valeur invalide pour settings.missed_reminder_policy")?;
        }

        Ok(settings)
    }

    /// Sauvegarde l'ensemble des paramètres dans SQLite.
    pub fn save(&self, settings: &Settings) -> Result<()> {
        let tx = self
            .conn
            .unchecked_transaction()
            .context("Impossible de démarrer la transaction de sauvegarde des paramètres")?;

        let pairs = [
            (KEY_AUTOSTART, serde_json::to_string(&settings.autostart)?),
            (
                KEY_NOTIFICATIONS_ENABLED,
                serde_json::to_string(&settings.notifications_enabled)?,
            ),
            (KEY_THEME, serde_json::to_string(&settings.theme)?),
            (KEY_TIMEZONE, serde_json::to_string(&settings.timezone)?),
            (
                KEY_DEFAULT_REMINDER_MINUTES,
                serde_json::to_string(&settings.default_reminder_minutes)?,
            ),
            (
                KEY_MISSED_REMINDER_POLICY,
                serde_json::to_string(&settings.missed_reminder_policy)?,
            ),
        ];

        for (key, value) in pairs {
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .with_context(|| format!("Échec de l'enregistrement du paramètre {}", key))?;
        }

        tx.commit()
            .context("Échec de la validation de la sauvegarde des paramètres")?;

        Ok(())
    }

    fn get_raw(&self, key: &str) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .with_context(|| format!("Échec de la lecture du paramètre {}", key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;

    #[test]
    fn save_and_load_settings() {
        let db = Database::open_in_memory().expect("open_in_memory");
        let repo = SettingsRepository::new(db.conn());

        // Valeurs par défaut si la table est vide
        let defaults = repo.load().expect("load defaults");
        assert_eq!(defaults, Settings::default());

        // Sauvegarde et relecture
        let custom = Settings {
            autostart: true,
            notifications_enabled: false,
            theme: Theme::Dark,
            timezone: "Europe/Paris".to_string(),
            default_reminder_minutes: vec![30, 15, 5],
            missed_reminder_policy: MissedReminderPolicy::NotifyLatest,
        };
        repo.save(&custom).expect("save custom");

        let reloaded = repo.load().expect("reload custom");
        assert_eq!(reloaded, custom);
    }
}


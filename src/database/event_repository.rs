use anyhow::{Context, Result};
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use crate::models::{Event, Reminder};

/// Accès aux données pour les événements et leurs rappels associés.
pub struct EventRepository<'a> {
    conn: &'a Connection,
}

impl<'a> EventRepository<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Insère un événement et ses rappels associés dans une transaction.
    pub fn create(&self, event: &Event, reminder_minutes: &[i32]) -> Result<()> {
        let tx = self
            .conn
            .unchecked_transaction()
            .context("Impossible de démarrer la transaction de création d'événement")?;

        tx.execute(
            "INSERT INTO events (id, title, description, starts_at, ends_at, enabled, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                event.id.to_string(),
                event.title,
                event.description,
                event.starts_at.timestamp(),
                event.ends_at.map(|dt| dt.timestamp()),
                i32::from(event.enabled),
                event.created_at.timestamp(),
                event.updated_at.timestamp(),
            ],
        )
        .context("Échec de l'insertion de l'événement")?;

        for &minutes in reminder_minutes {
            tx.execute(
                "INSERT OR IGNORE INTO reminders (event_id, minutes_before, notified, notified_at)
                 VALUES (?1, ?2, 0, NULL)",
                params![event.id.to_string(), minutes],
            )
            .context("Échec de l'insertion d'un rappel")?;
        }

        tx.commit()
            .context("Échec de la validation de la transaction d'événement")?;

        Ok(())
    }

    /// Récupère un événement par son UUID.
    pub fn get_by_id(&self, id: Uuid) -> Result<Option<Event>> {
        self.conn
            .query_row(
                "SELECT id, title, description, starts_at, ends_at, enabled, created_at, updated_at
                 FROM events
                 WHERE id = ?1",
                params![id.to_string()],
                row_to_event,
            )
            .optional()
            .context("Échec de la lecture de l'événement")
    }

    /// Liste tous les événements triés par date de début croissante.
    pub fn list_all(&self) -> Result<Vec<Event>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, title, description, starts_at, ends_at, enabled, created_at, updated_at
                 FROM events
                 ORDER BY starts_at ASC",
            )
            .context("Échec de la préparation de la requête list_all")?;

        let rows = stmt
            .query_map([], row_to_event)
            .context("Échec de l'exécution de list_all")?;

        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("Échec du décodage des événements")
    }

    /// Liste uniquement les événements actifs triés par date de début croissante.
    pub fn list_enabled(&self) -> Result<Vec<Event>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, title, description, starts_at, ends_at, enabled, created_at, updated_at
                 FROM events
                 WHERE enabled = 1
                 ORDER BY starts_at ASC",
            )
            .context("Échec de la préparation de la requête list_enabled")?;

        let rows = stmt
            .query_map([], row_to_event)
            .context("Échec de l'exécution de list_enabled")?;

        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("Échec du décodage des événements actifs")
    }

    /// Met à jour un événement existant. Retourne `true` si une ligne a été modifiée.
    pub fn update(&self, event: &Event) -> Result<bool> {
        let updated_at = Utc::now().timestamp();
        let affected = self
            .conn
            .execute(
                "UPDATE events
                 SET title = ?2, description = ?3, starts_at = ?4, ends_at = ?5, enabled = ?6, updated_at = ?7
                 WHERE id = ?1",
                params![
                    event.id.to_string(),
                    event.title,
                    event.description,
                    event.starts_at.timestamp(),
                    event.ends_at.map(|dt| dt.timestamp()),
                    i32::from(event.enabled),
                    updated_at,
                ],
            )
            .context("Échec de la mise à jour de l'événement")?;

        Ok(affected > 0)
    }

    /// Active ou désactive un événement.
    pub fn set_enabled(&self, id: Uuid, enabled: bool) -> Result<bool> {
        let updated_at = Utc::now().timestamp();
        let affected = self
            .conn
            .execute(
                "UPDATE events SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
                params![id.to_string(), i32::from(enabled), updated_at],
            )
            .context("Échec de la modification d'état de l'événement")?;

        Ok(affected > 0)
    }

    /// Supprime un événement (les rappels associés sont supprimés par cascade).
    pub fn delete(&self, id: Uuid) -> Result<bool> {
        let affected = self
            .conn
            .execute("DELETE FROM events WHERE id = ?1", params![id.to_string()])
            .context("Échec de la suppression de l'événement")?;

        Ok(affected > 0)
    }

    /// Liste les rappels associés à un événement, du plus lointain au plus proche.
    pub fn list_reminders_for_event(&self, event_id: Uuid) -> Result<Vec<Reminder>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, event_id, minutes_before, notified, notified_at
                 FROM reminders
                 WHERE event_id = ?1
                 ORDER BY minutes_before DESC",
            )
            .context("Échec de la préparation de list_reminders_for_event")?;

        let rows = stmt
            .query_map(params![event_id.to_string()], row_to_reminder)
            .context("Échec de la lecture des rappels")?;

        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("Échec du décodage des rappels")
    }

    /// Ajoute un rappel à un événement. Échoue si ce délai existe déjà pour cet événement.
    pub fn add_reminder(&self, event_id: Uuid, minutes_before: i32) -> Result<Reminder> {
        self.conn
            .execute(
                "INSERT INTO reminders (event_id, minutes_before, notified, notified_at)
                 VALUES (?1, ?2, 0, NULL)",
                params![event_id.to_string(), minutes_before],
            )
            .context("Échec de l'ajout du rappel")?;

        let id = self.conn.last_insert_rowid();
        Ok(Reminder {
            id,
            event_id,
            minutes_before,
            notified: false,
            notified_at: None,
        })
    }

    /// Remplace les rappels non encore notifiés d'un événement par une nouvelle liste de délais.
    pub fn replace_reminders(&self, event_id: Uuid, minutes_before: &[i32]) -> Result<()> {
        let tx = self
            .conn
            .unchecked_transaction()
            .context("Impossible de démarrer la transaction replace_reminders")?;

        tx.execute(
            "DELETE FROM reminders WHERE event_id = ?1",
            params![event_id.to_string()],
        )
        .context("Échec de la suppression des anciens rappels")?;

        for &minutes in minutes_before {
            tx.execute(
                "INSERT OR IGNORE INTO reminders (event_id, minutes_before, notified, notified_at)
                 VALUES (?1, ?2, 0, NULL)",
                params![event_id.to_string(), minutes],
            )
            .context("Échec de l'insertion du rappel")?;
        }

        tx.commit()
            .context("Échec de la validation de replace_reminders")?;
        Ok(())
    }

    /// Supprime un rappel par son identifiant.
    pub fn delete_reminder(&self, reminder_id: i64) -> Result<bool> {
        let affected = self
            .conn
            .execute("DELETE FROM reminders WHERE id = ?1", params![reminder_id])
            .context("Échec de la suppression du rappel")?;
        Ok(affected > 0)
    }

    /// Marque un rappel comme notifié de façon atomique (ne le modifie que s'il ne l'est pas déjà).
    pub fn mark_reminder_notified(&self, reminder_id: i64, notified_at: DateTime<Utc>) -> Result<bool> {
        let affected = self
            .conn
            .execute(
                "UPDATE reminders
                 SET notified = 1, notified_at = ?2
                 WHERE id = ?1 AND notified = 0",
                params![reminder_id, notified_at.timestamp()],
            )
            .context("Échec du marquage de notification du rappel")?;

        Ok(affected > 0)
    }

    /// Retourne tous les rappels en attente (`notified = 0`) dont l'événement est actif (`enabled = 1`).
    pub fn list_pending_reminders(&self) -> Result<Vec<(Event, Reminder)>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT
                    e.id, e.title, e.description, e.starts_at, e.ends_at, e.enabled, e.created_at, e.updated_at,
                    r.id, r.event_id, r.minutes_before, r.notified, r.notified_at
                 FROM reminders r
                 INNER JOIN events e ON e.id = r.event_id
                 WHERE e.enabled = 1 AND r.notified = 0
                 ORDER BY e.starts_at ASC, r.minutes_before DESC",
            )
            .context("Échec de la préparation de list_pending_reminders")?;

        let rows = stmt
            .query_map([], |row| {
                let event = row_to_event_offset(row, 0)?;
                let reminder = row_to_reminder_offset(row, 8)?;
                Ok((event, reminder))
            })
            .context("Échec de la lecture des rappels en attente")?;

        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("Échec du décodage des rappels en attente")
    }

    /// Retourne l'historique des notifications déjà envoyées, trié du plus récent au plus ancien.
    pub fn list_notification_history(&self, limit: usize) -> Result<Vec<(Event, Reminder)>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT
                    e.id, e.title, e.description, e.starts_at, e.ends_at, e.enabled, e.created_at, e.updated_at,
                    r.id, r.event_id, r.minutes_before, r.notified, r.notified_at
                 FROM reminders r
                 INNER JOIN events e ON e.id = r.event_id
                 WHERE r.notified = 1
                 ORDER BY r.notified_at DESC, e.starts_at DESC
                 LIMIT ?1",
            )
            .context("Échec de la préparation de list_notification_history")?;

        let rows = stmt
            .query_map(params![limit as i64], |row| {
                let event = row_to_event_offset(row, 0)?;
                let reminder = row_to_reminder_offset(row, 8)?;
                Ok((event, reminder))
            })
            .context("Échec de la lecture de l'historique des notifications")?;

        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("Échec du décodage de l'historique des notifications")
    }
}

fn timestamp_to_utc(ts: i64) -> rusqlite::Result<DateTime<Utc>> {
    Utc.timestamp_opt(ts, 0).single().ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Integer,
            format!("Timestamp UTC invalide: {}", ts).into(),
        )
    })
}

fn parse_uuid(s: String, col: usize) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(&s).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(col, rusqlite::types::Type::Text, Box::new(err))
    })
}

fn row_to_event(row: &Row<'_>) -> rusqlite::Result<Event> {
    row_to_event_offset(row, 0)
}

fn row_to_event_offset(row: &Row<'_>, offset: usize) -> rusqlite::Result<Event> {
    let id_str: String = row.get(offset)?;
    let starts_ts: i64 = row.get(offset + 3)?;
    let ends_ts: Option<i64> = row.get(offset + 4)?;
    let enabled_int: i32 = row.get(offset + 5)?;
    let created_ts: i64 = row.get(offset + 6)?;
    let updated_ts: i64 = row.get(offset + 7)?;

    Ok(Event {
        id: parse_uuid(id_str, offset)?,
        title: row.get(offset + 1)?,
        description: row.get(offset + 2)?,
        starts_at: timestamp_to_utc(starts_ts)?,
        ends_at: ends_ts.map(timestamp_to_utc).transpose()?,
        enabled: enabled_int != 0,
        created_at: timestamp_to_utc(created_ts)?,
        updated_at: timestamp_to_utc(updated_ts)?,
    })
}

fn row_to_reminder(row: &Row<'_>) -> rusqlite::Result<Reminder> {
    row_to_reminder_offset(row, 0)
}

fn row_to_reminder_offset(row: &Row<'_>, offset: usize) -> rusqlite::Result<Reminder> {
    let event_id_str: String = row.get(offset + 1)?;
    let notified_int: i32 = row.get(offset + 3)?;
    let notified_ts: Option<i64> = row.get(offset + 4)?;

    Ok(Reminder {
        id: row.get(offset)?,
        event_id: parse_uuid(event_id_str, offset + 1)?,
        minutes_before: row.get(offset + 2)?,
        notified: notified_int != 0,
        notified_at: notified_ts.map(timestamp_to_utc).transpose()?,
    })
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::database::Database;
    use crate::models::DEFAULT_REMINDER_MINUTES;

    #[test]
    fn crud_events_and_reminders() {
        let db = Database::open_in_memory().expect("open_in_memory");
        let repo = EventRepository::new(db.conn());

        let starts = Utc::now() + Duration::hours(2);
        let ends = Some(starts + Duration::hours(3));
        let mut event = Event::new("Stream WoWS", "Session communautaire", starts, ends);

        repo.create(&event, DEFAULT_REMINDER_MINUTES)
            .expect("create event");

        let fetched = repo
            .get_by_id(event.id)
            .expect("get_by_id")
            .expect("event should exist");
        assert_eq!(fetched.title, "Stream WoWS");
        assert_eq!(fetched.description, "Session communautaire");
        assert!(fetched.enabled);

        let reminders = repo
            .list_reminders_for_event(event.id)
            .expect("list_reminders");
        assert_eq!(reminders.len(), 4);
        assert_eq!(
            reminders.iter().map(|r| r.minutes_before).collect::<Vec<_>>(),
            vec![15, 10, 5, 0]
        );

        // Doublon interdit par la contrainte UNIQUE(event_id, minutes_before)
        assert!(repo.add_reminder(event.id, 15).is_err());

        // Ajout d'un nouveau délai
        let extra = repo.add_reminder(event.id, 30).expect("add_reminder 30");
        assert_eq!(extra.minutes_before, 30);

        // Marquage atomique de notification
        let now = Utc::now();
        assert!(repo.mark_reminder_notified(extra.id, now).expect("mark 1"));
        assert!(!repo.mark_reminder_notified(extra.id, now).expect("mark 2"));

        // Mise à jour de l'événement
        event.title = "Stream World of Warships".to_string();
        assert!(repo.update(&event).expect("update"));
        let updated = repo.get_by_id(event.id).unwrap().unwrap();
        assert_eq!(updated.title, "Stream World of Warships");

        // Désactivation : ne doit plus apparaître dans list_pending_reminders
        assert!(repo.set_enabled(event.id, false).expect("disable"));
        assert!(repo.list_enabled().expect("list_enabled").is_empty());
        assert!(repo.list_pending_reminders().expect("pending").is_empty());

        // Réactivation : 4 rappels encore en attente (celui de 30 min a été notifié)
        assert!(repo.set_enabled(event.id, true).expect("enable"));
        assert_eq!(repo.list_pending_reminders().expect("pending").len(), 4);

        // Suppression : cascade sur les rappels
        assert!(repo.delete(event.id).expect("delete"));
        assert!(repo.get_by_id(event.id).unwrap().is_none());
        assert!(repo.list_reminders_for_event(event.id).unwrap().is_empty());
    }
}


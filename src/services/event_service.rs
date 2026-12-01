use std::collections::BTreeSet;

use anyhow::{Result, bail};
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use rusqlite::Connection;
use uuid::Uuid;

use crate::database::EventRepository;
use crate::models::{Event, Reminder, Settings};

/// Représente une prochaine notification calculée à partir d'un événement actif et d'un rappel en attente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledNotification {
    pub event: Event,
    pub reminder: Reminder,
    pub trigger_at: DateTime<Utc>,
}

/// Couche applicative pour la gestion des événements, dates/heures et rappels.
pub struct EventService<'a> {
    conn: &'a Connection,
}

impl<'a> EventService<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Valide et normalise une liste de délais de rappel (positifs ou nuls, uniques, triés décroissants).
    pub fn normalize_reminder_minutes(minutes: &[i32]) -> Result<Vec<i32>> {
        let mut unique = BTreeSet::new();
        for &m in minutes {
            if m < 0 {
                bail!("Un délai de rappel ne peut pas être négatif ({} min)", m);
            }
            unique.insert(m);
        }
        Ok(unique.into_iter().rev().collect())
    }

    /// Parse une date (`YYYY-MM-DD`) et une heure (`HH:MM` ou `HH:MM:SS`) dans le fuseau configuré
    /// et retourne l'horodatage UTC correspondant.
    pub fn parse_local_datetime(
        settings: &Settings,
        date_str: &str,
        time_str: &str,
    ) -> Result<DateTime<Utc>> {
        let date = NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d")
            .map_err(|e| anyhow::anyhow!("Date invalide '{}' (attendu YYYY-MM-DD): {}", date_str, e))?;

        let time_trimmed = time_str.trim();
        let time = NaiveTime::parse_from_str(time_trimmed, "%H:%M")
            .or_else(|_| NaiveTime::parse_from_str(time_trimmed, "%H:%M:%S"))
            .map_err(|e| {
                anyhow::anyhow!(
                    "Heure invalide '{}' (attendu HH:MM ou HH:MM:SS): {}",
                    time_str,
                    e
                )
            })?;

        let naive = date.and_time(time);
        settings
            .local_naive_to_utc(naive)
            .ok_or_else(|| anyhow::anyhow!("Date/heure introuvable dans le fuseau {}", settings.timezone))
    }

    /// Crée un nouvel événement validé avec ses rappels (ou ceux par défaut des paramètres).
    pub fn create_event(
        &self,
        title: &str,
        description: &str,
        starts_at: DateTime<Utc>,
        ends_at: Option<DateTime<Utc>>,
        reminder_minutes: Option<&[i32]>,
        settings: &Settings,
    ) -> Result<Event> {
        let clean_title = validate_title(title)?;
        validate_time_range(starts_at, ends_at)?;

        let raw_minutes = reminder_minutes.unwrap_or(&settings.default_reminder_minutes);
        let minutes = Self::normalize_reminder_minutes(raw_minutes)?;

        let event = Event::new(clean_title, description.trim(), starts_at, ends_at);
        EventRepository::new(self.conn).create(&event, &minutes)?;
        Ok(event)
    }

    /// Modifie un événement existant et met éventuellement à jour ses rappels.
    #[allow(clippy::too_many_arguments)]
    pub fn update_event(
        &self,
        id: Uuid,
        title: &str,
        description: &str,
        starts_at: DateTime<Utc>,
        ends_at: Option<DateTime<Utc>>,
        enabled: bool,
        reminder_minutes: Option<&[i32]>,
    ) -> Result<Event> {
        let clean_title = validate_title(title)?;
        validate_time_range(starts_at, ends_at)?;

        let repo = EventRepository::new(self.conn);
        let mut event = repo
            .get_by_id(id)?
            .ok_or_else(|| anyhow::anyhow!("Événement introuvable: {}", id))?;

        event.title = clean_title;
        event.description = description.trim().to_string();
        event.starts_at = starts_at;
        event.ends_at = ends_at;
        event.enabled = enabled;
        event.updated_at = Utc::now();

        repo.update(&event)?;

        if let Some(raw_minutes) = reminder_minutes {
            let minutes = Self::normalize_reminder_minutes(raw_minutes)?;
            repo.replace_reminders(id, &minutes)?;
        }

        Ok(event)
    }

    /// Supprime un événement et ses rappels associés.
    pub fn delete_event(&self, id: Uuid) -> Result<bool> {
        EventRepository::new(self.conn).delete(id)
    }

    /// Active ou désactive un événement.
    pub fn set_event_enabled(&self, id: Uuid, enabled: bool) -> Result<bool> {
        EventRepository::new(self.conn).set_enabled(id, enabled)
    }

    /// Remplace la configuration des rappels d'un événement existant.
    pub fn configure_reminders(&self, event_id: Uuid, minutes_before: &[i32]) -> Result<Vec<Reminder>> {
        let repo = EventRepository::new(self.conn);
        if repo.get_by_id(event_id)?.is_none() {
            bail!("Événement introuvable: {}", event_id);
        }

        let normalized = Self::normalize_reminder_minutes(minutes_before)?;
        repo.replace_reminders(event_id, &normalized)?;
        repo.list_reminders_for_event(event_id)
    }

    /// Récupère un événement et ses rappels.
    pub fn get_event_with_reminders(&self, id: Uuid) -> Result<Option<(Event, Vec<Reminder>)>> {
        let repo = EventRepository::new(self.conn);
        let Some(event) = repo.get_by_id(id)? else {
            return Ok(None);
        };
        let reminders = repo.list_reminders_for_event(id)?;
        Ok(Some((event, reminders)))
    }

    /// Liste tous les événements avec leurs rappels respectifs.
    pub fn list_events_with_reminders(&self) -> Result<Vec<(Event, Vec<Reminder>)>> {
        let repo = EventRepository::new(self.conn);
        let events = repo.list_all()?;
        let mut result = Vec::with_capacity(events.len());
        for event in events {
            let reminders = repo.list_reminders_for_event(event.id)?;
            result.push((event, reminders));
        }
        Ok(result)
    }

    /// Retourne le prochain événement actif à venir par rapport à `now`.
    pub fn next_upcoming_event(&self, now: DateTime<Utc>) -> Result<Option<Event>> {
        let enabled = EventRepository::new(self.conn).list_enabled()?;
        Ok(enabled.into_iter().find(|e| e.starts_at >= now))
    }

    /// Retourne les événements actifs du jour (dans le fuseau configuré).
    pub fn events_for_day(&self, settings: &Settings, now: DateTime<Utc>) -> Result<Vec<Event>> {
        let today_str = settings.format_datetime(now, "%Y-%m-%d");
        let all = EventRepository::new(self.conn).list_all()?;
        Ok(all
            .into_iter()
            .filter(|e| settings.format_datetime(e.starts_at, "%Y-%m-%d") == today_str)
            .collect())
    }

    /// Retourne les événements à venir (`starts_at >= now`).
    pub fn upcoming_events(&self, now: DateTime<Utc>) -> Result<Vec<Event>> {
        let all = EventRepository::new(self.conn).list_all()?;
        Ok(all.into_iter().filter(|e| e.starts_at >= now).collect())
    }

    /// Retourne les événements récemment terminés dans la fenêtre `within`.
    pub fn recently_finished_events(
        &self,
        now: DateTime<Utc>,
        within: Duration,
    ) -> Result<Vec<Event>> {
        let cutoff = now - within;
        let all = EventRepository::new(self.conn).list_all()?;
        Ok(all
            .into_iter()
            .filter(|e| {
                let end = e.ends_at.unwrap_or(e.starts_at);
                end < now && end >= cutoff
            })
            .collect())
    }

    /// Calcule et trie les prochaines notifications en attente pour les événements actifs.
    pub fn pending_notifications(&self) -> Result<Vec<ScheduledNotification>> {
        let pairs = EventRepository::new(self.conn).list_pending_reminders()?;
        let mut scheduled: Vec<ScheduledNotification> = pairs
            .into_iter()
            .map(|(event, reminder)| {
                let trigger_at = reminder.trigger_at(event.starts_at);
                ScheduledNotification {
                    event,
                    reminder,
                    trigger_at,
                }
            })
            .collect();

        scheduled.sort_by_key(|n| (n.trigger_at, n.event.starts_at));
        Ok(scheduled)
    }
}

fn validate_title(title: &str) -> Result<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        bail!("Le titre de l'événement ne peut pas être vide");
    }
    Ok(trimmed.to_string())
}

fn validate_time_range(starts_at: DateTime<Utc>, ends_at: Option<DateTime<Utc>>) -> Result<()> {
    if let Some(end) = ends_at
        && end < starts_at
    {
        bail!("La date de fin doit être postérieure ou égale à la date de début");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;

    #[test]
    fn create_validate_and_update_event() {
        let db = Database::open_in_memory().unwrap();
        let service = EventService::new(db.conn());
        let settings = Settings::default();

        let starts = EventService::parse_local_datetime(&settings, "2026-12-17", "17:00").unwrap();
        let ends = EventService::parse_local_datetime(&settings, "2026-12-17", "20:00").unwrap();

        // Titre vide refusé
        assert!(
            service
                .create_event("   ", "desc", starts, Some(ends), None, &settings)
                .is_err()
        );

        // Date de fin antérieure au début refusée
        assert!(
            service
                .create_event("Stream", "desc", ends, Some(starts), None, &settings)
                .is_err()
        );

        // Création valide avec rappels par défaut
        let created = service
            .create_event("Stream WoWS", "Communautaire", starts, Some(ends), None, &settings)
            .unwrap();

        let (_, reminders) = service
            .get_event_with_reminders(created.id)
            .unwrap()
            .unwrap();
        assert_eq!(
            reminders.iter().map(|r| r.minutes_before).collect::<Vec<_>>(),
            vec![15, 10, 5, 0]
        );

        // Reconfiguration des rappels avec doublons + tri automatique
        let updated_reminders = service
            .configure_reminders(created.id, &[5, 30, 5, 0])
            .unwrap();
        assert_eq!(
            updated_reminders
                .iter()
                .map(|r| r.minutes_before)
                .collect::<Vec<_>>(),
            vec![30, 5, 0]
        );

        // Délai négatif refusé
        assert!(service.configure_reminders(created.id, &[-5]).is_err());

        // Calcul des notifications triées chronologiquement
        let pending = service.pending_notifications().unwrap();
        assert_eq!(pending.len(), 3);
        assert_eq!(pending[0].reminder.minutes_before, 30);
        assert_eq!(pending[1].reminder.minutes_before, 5);
        assert_eq!(pending[2].reminder.minutes_before, 0);
        assert_eq!(pending[0].trigger_at, starts - Duration::minutes(30));

        // Mise à jour + désactivation
        let modified = service
            .update_event(
                created.id,
                "Stream WoWS Soir",
                "Mise à jour",
                starts,
                Some(ends),
                false,
                Some(&[10, 0]),
            )
            .unwrap();
        assert_eq!(modified.title, "Stream WoWS Soir");
        assert!(!modified.enabled);
        assert!(service.pending_notifications().unwrap().is_empty());

        // Réactivation et suppression
        assert!(service.set_event_enabled(created.id, true).unwrap());
        assert_eq!(service.pending_notifications().unwrap().len(), 2);
        assert!(service.delete_event(created.id).unwrap());
    }

    #[test]
    fn query_today_upcoming_and_finished_events() {
        let db = Database::open_in_memory().unwrap();
        let service = EventService::new(db.conn());
        let settings = Settings::default();

        let now = EventService::parse_local_datetime(&settings, "2026-12-17", "15:00").unwrap();
        let finished_start = now - Duration::hours(3);
        let finished_end = now - Duration::hours(1);
        let later_today = now + Duration::hours(2);
        let tomorrow = now + Duration::days(1);

        let e_finished = service
            .create_event("Passé", "", finished_start, Some(finished_end), None, &settings)
            .unwrap();
        let e_today = service
            .create_event("Aujourd'hui", "", later_today, None, None, &settings)
            .unwrap();
        let _e_tomorrow = service
            .create_event("Demain", "", tomorrow, None, None, &settings)
            .unwrap();

        let next = service.next_upcoming_event(now).unwrap().unwrap();
        assert_eq!(next.id, e_today.id);

        let today = service.events_for_day(&settings, now).unwrap();
        assert_eq!(today.len(), 2);

        let upcoming = service.upcoming_events(now).unwrap();
        assert_eq!(upcoming.len(), 2);

        let recent = service
            .recently_finished_events(now, Duration::hours(4))
            .unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].id, e_finished.id);
    }
}

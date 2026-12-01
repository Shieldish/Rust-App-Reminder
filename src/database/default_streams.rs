use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::models::DEFAULT_REMINDER_MINUTES;

const SEED_KEY: &str = "official_wows_stream_schedule_2026_12";
const SOURCE_URL: &str =
    "https://worldofwarships.com/fr/news/community/community-drops-december-26/";

struct Stream {
    title: &'static str,
    description: &'static str,
    start_date: &'static str,
    start_time: &'static str,
    end_time: Option<&'static str>,
}

const STREAMS: &[Stream] = &[
    Stream {
        title: "Stream des fêtes — tchèque",
        description: "Stream officiel tchèque. Horaire annoncé en UTC.",
        start_date: "2026-12-04",
        start_time: "17:00",
        end_time: Some("19:00"),
    },
    Stream {
        title: "Stream des fêtes — français",
        description: "Stream officiel français. Horaire annoncé en UTC.",
        start_date: "2026-12-08",
        start_time: "17:00",
        end_time: Some("19:00"),
    },
    Stream {
        title: "Stream des fêtes — allemand",
        description: "Stream officiel allemand. Horaire annoncé en UTC.",
        start_date: "2026-12-09",
        start_time: "17:00",
        end_time: Some("19:00"),
    },
    Stream {
        title: "Stream des fêtes — polonais",
        description: "Stream officiel polonais. Horaire annoncé en UTC.",
        start_date: "2026-12-16",
        start_time: "17:00",
        end_time: Some("19:00"),
    },
    Stream {
        title: "Stream des fêtes — anglais",
        description: "Stream principal officiel en anglais. Début : 09:00 PT (17:00 UTC).",
        start_date: "2026-12-17",
        start_time: "17:00",
        end_time: None,
    },
];

/// Précharge une seule fois les streams annoncés avec une heure précise sur la page officielle.
pub fn seed_official_streams(conn: &Connection) -> Result<bool> {
    let already_seeded: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM settings WHERE key = ?1)",
            params![SEED_KEY],
            |row| row.get(0),
        )
        .context("Impossible de vérifier si le programme officiel a déjà été préchargé")?;
    if already_seeded {
        return Ok(false);
    }

    let tx = conn
        .unchecked_transaction()
        .context("Impossible de démarrer la transaction de préchargement des streams")?;
    for stream in STREAMS {
        let starts_at = parse_utc(stream.start_date, stream.start_time)?;
        let ends_at = stream
            .end_time
            .map(|time| parse_utc(stream.start_date, time))
            .transpose()?;
        let id = Uuid::new_v4();
        let now = Utc::now().timestamp();

        tx.execute(
            "INSERT INTO events (id, title, description, starts_at, ends_at, enabled, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?6)",
            params![
                id.to_string(),
                stream.title,
                format!("{} Source : {}", stream.description, SOURCE_URL),
                starts_at.timestamp(),
                ends_at.map(|time| time.timestamp()),
                now,
            ],
        )
        .with_context(|| format!("Impossible de précharger l'événement '{}'", stream.title))?;

        for &minutes_before in DEFAULT_REMINDER_MINUTES {
            tx.execute(
                "INSERT INTO reminders (event_id, minutes_before, notified, notified_at)
                 VALUES (?1, ?2, 0, NULL)",
                params![id.to_string(), minutes_before],
            )
            .with_context(|| {
                format!("Impossible de précharger les rappels de '{}'", stream.title)
            })?;
        }
    }

    tx.execute(
        "INSERT INTO settings (key, value) VALUES (?1, 'true')",
        params![SEED_KEY],
    )
    .context("Impossible d'enregistrer l'état du préchargement des streams")?;
    tx.commit()
        .context("Impossible de valider le préchargement des streams")?;

    Ok(true)
}

fn parse_utc(date: &str, time: &str) -> Result<DateTime<Utc>> {
    let date = NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .with_context(|| format!("Date de stream invalide : {}", date))?;
    let time = NaiveTime::parse_from_str(time, "%H:%M")
        .with_context(|| format!("Heure de stream invalide : {}", time))?;
    Ok(date.and_time(time).and_utc())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{Database, EventRepository};

    #[test]
    fn seeds_all_explicit_stream_times_once_with_default_reminders() {
        let db = Database::open_in_memory().unwrap();

        assert!(seed_official_streams(db.conn()).unwrap());
        assert!(!seed_official_streams(db.conn()).unwrap());

        let repo = EventRepository::new(db.conn());
        let events = repo.list_all().unwrap();
        assert_eq!(events.len(), 5);
        assert_eq!(
            events
                .iter()
                .map(|event| event.starts_at.format("%Y-%m-%d %H:%M").to_string())
                .collect::<Vec<_>>(),
            [
                "2026-12-04 17:00",
                "2026-12-08 17:00",
                "2026-12-09 17:00",
                "2026-12-16 17:00",
                "2026-12-17 17:00",
            ]
        );
        assert_eq!(
            repo.list_reminders_for_event(events[0].id)
                .unwrap()
                .iter()
                .map(|reminder| reminder.minutes_before)
                .collect::<Vec<_>>(),
            [15, 10, 5, 0]
        );
        assert_eq!(
            events[0].ends_at.unwrap().format("%H:%M").to_string(),
            "19:00"
        );
        assert_eq!(events[4].ends_at, None);
    }
}

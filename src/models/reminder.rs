use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Délais de rappel par défaut (en minutes avant le début de l'événement).
pub const DEFAULT_REMINDER_MINUTES: &[i32] = &[15, 10, 5, 0];

/// Représente un rappel associé à un événement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: i64,
    pub event_id: Uuid,
    pub minutes_before: i32,
    pub notified: bool,
    pub notified_at: Option<DateTime<Utc>>,
}

impl Reminder {
    /// Crée un nouveau rappel non encore persisté (`id = 0`).
    pub fn new(event_id: Uuid, minutes_before: i32) -> Self {
        Self {
            id: 0,
            event_id,
            minutes_before,
            notified: false,
            notified_at: None,
        }
    }

    /// Calcule l'horodatage UTC auquel ce rappel doit être déclenché.
    pub fn trigger_at(&self, event_starts_at: DateTime<Utc>) -> DateTime<Utc> {
        event_starts_at - Duration::minutes(i64::from(self.minutes_before))
    }
}

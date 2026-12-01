use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use super::reminder::DEFAULT_REMINDER_MINUTES;

pub const DEFAULT_TIMEZONE: &str = "Africa/Lome";

/// Thème visuel de l'interface graphique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Dark,
    Light,
}

/// Politique appliquée aux rappels manqués (ex. lorsque l'ordinateur était éteint).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MissedReminderPolicy {
    #[default]
    Ignore,
    NotifyLatest,
    NotifyAll,
}

/// Paramètres persistés de l'application StreamAlert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub autostart: bool,
    pub notifications_enabled: bool,
    pub theme: Theme,
    pub timezone: String,
    pub default_reminder_minutes: Vec<i32>,
    pub missed_reminder_policy: MissedReminderPolicy,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autostart: false,
            notifications_enabled: true,
            theme: Theme::default(),
            timezone: DEFAULT_TIMEZONE.to_string(),
            default_reminder_minutes: DEFAULT_REMINDER_MINUTES.to_vec(),
            missed_reminder_policy: MissedReminderPolicy::default(),
        }
    }
}

impl Settings {
    /// Formate un horodatage UTC selon le fuseau horaire configuré (`Africa/Lome`, `local`, etc.).
    pub fn format_datetime(&self, utc: DateTime<Utc>, fmt: &str) -> String {
        if self.timezone.eq_ignore_ascii_case("local") {
            return utc.with_timezone(&Local).format(fmt).to_string();
        }
        match self.timezone.parse::<Tz>() {
            Ok(tz) => utc.with_timezone(&tz).format(fmt).to_string(),
            Err(_) => utc.with_timezone(&Local).format(fmt).to_string(),
        }
    }

    /// Convertit une date/heure locale (dans le fuseau configuré) en `DateTime<Utc>`.
    pub fn local_naive_to_utc(&self, naive: NaiveDateTime) -> Option<DateTime<Utc>> {
        if self.timezone.eq_ignore_ascii_case("local") {
            return Local.from_local_datetime(&naive).earliest().map(|dt| dt.with_timezone(&Utc));
        }
        match self.timezone.parse::<Tz>() {
            Ok(tz) => tz
                .from_local_datetime(&naive)
                .earliest()
                .map(|dt| dt.with_timezone(&Utc)),
            Err(_) => Local
                .from_local_datetime(&naive)
                .earliest()
                .map(|dt| dt.with_timezone(&Utc)),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    #[test]
    fn default_timezone_is_africa_lome() {
        let settings = Settings::default();
        assert_eq!(settings.timezone, "Africa/Lome");

        let naive = NaiveDate::from_ymd_opt(2026, 12, 17)
            .unwrap()
            .and_hms_opt(17, 0, 0)
            .unwrap();
        let utc = settings.local_naive_to_utc(naive).unwrap();
        assert_eq!(settings.format_datetime(utc, "%Y-%m-%d %H:%M"), "2026-12-17 17:00");
    }
}

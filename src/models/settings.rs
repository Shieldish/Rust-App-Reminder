use serde::{Deserialize, Serialize};

use super::reminder::DEFAULT_REMINDER_MINUTES;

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
            timezone: "local".to_string(),
            default_reminder_minutes: DEFAULT_REMINDER_MINUTES.to_vec(),
            missed_reminder_policy: MissedReminderPolicy::default(),
        }
    }
}

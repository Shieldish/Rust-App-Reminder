use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use tracing::info;
use winrt_toast_reborn::content::text::TextPlacement;
use winrt_toast_reborn::{Text, Toast, ToastDuration, ToastManager};

use crate::models::Settings;
use crate::scheduler::{NotificationPayload, Notifier};

/// Modèle formaté d'une notification Windows prête à être affichée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationMessage {
    pub title: String,
    pub body: String,
    pub attribution: String,
}

impl NotificationMessage {
    /// Construit le modèle de notification à partir d'un `NotificationPayload`
    /// et des paramètres utilisateur (fuseau horaire).
    pub fn from_payload(payload: &NotificationPayload, settings: &Settings) -> Self {
        let timing = match payload.reminder.minutes_before {
            0 => "L'événement commence maintenant !".to_string(),
            1 => "L'événement commence dans 1 minute.".to_string(),
            m => format!("L'événement commence dans {} minutes.", m),
        };

        let timing_line = if payload.is_missed {
            format!("[Rappel manqué] {}", timing)
        } else {
            timing
        };

        let body = if payload.event.description.trim().is_empty() {
            timing_line
        } else {
            let short_desc = truncate_chars(payload.event.description.trim(), 120);
            format!("{}\n{}", timing_line, short_desc)
        };

        let date_str = settings.format_datetime(payload.event.starts_at, "%d/%m/%Y");
        let time_str = settings.format_datetime(payload.event.starts_at, "%Hh%M");
        let attribution = format!("Date : {} — Heure : {}", date_str, time_str);

        Self {
            title: payload.event.title.clone(),
            body,
            attribution,
        }
    }
}

/// Implémentation native Windows Toast utilisant `winrt-toast-reborn`.
pub struct WindowsToastNotifier {
    settings: Arc<Mutex<Settings>>,
    aum_id: String,
}

impl WindowsToastNotifier {
    pub fn new(settings: Arc<Mutex<Settings>>) -> Self {
        Self {
            settings,
            aum_id: ToastManager::POWERSHELL_AUM_ID.to_string(),
        }
    }

    /// Affiche une notification Windows Toast à partir d'un `NotificationMessage`.
    pub fn show_message(&self, msg: &NotificationMessage) -> Result<()> {
        let manager = ToastManager::new(&self.aum_id);
        let mut toast = Toast::new();
        toast
            .text1(&msg.title)
            .text2(&msg.body)
            .text3(Text::new(&msg.attribution).with_placement(TextPlacement::Attribution))
            .duration(ToastDuration::Long);

        manager
            .show(&toast)
            .map_err(|e| anyhow::anyhow!("Échec d'affichage du Toast Windows: {}", e))?;

        info!(title = %msg.title, "Notification Windows Toast affichée");
        Ok(())
    }

    /// Envoie une notification de test pour vérifier le bon fonctionnement sous Windows 11.
    pub fn send_test_notification(&self) -> Result<()> {
        let msg = NotificationMessage {
            title: "StreamAlert — Test".to_string(),
            body: "Les notifications natives Windows fonctionnent correctement.".to_string(),
            attribution: "StreamAlert".to_string(),
        };
        self.show_message(&msg)
    }
}

impl Notifier for WindowsToastNotifier {
    fn notify(&self, payload: &NotificationPayload) -> Result<()> {
        let settings = self
            .settings
            .lock()
            .map_err(|e| anyhow::anyhow!("Verrou settings empoisonné: {}", e))?
            .clone();
        let msg = NotificationMessage::from_payload(payload, &settings);
        self.show_message(&msg)
            .with_context(|| format!("Impossible d'afficher le rappel pour '{}'", payload.event.title))
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", collected)
    } else {
        collected
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::models::{Event, Reminder};

    #[test]
    fn formats_notification_message_in_lome_timezone() {
        let settings = Settings::default();
        let starts = crate::services::EventService::parse_local_datetime(
            &settings,
            "2026-12-17",
            "17:00",
        )
        .unwrap();
        let event = Event::new(
            "Stream World of Warships",
            "Batailles navales avec la communauté",
            starts,
            None,
        );
        let reminder = Reminder::new(event.id, 15);
        let payload = NotificationPayload {
            trigger_at: starts - Duration::minutes(15),
            event,
            reminder,
            is_missed: false,
        };

        let msg = NotificationMessage::from_payload(&payload, &settings);
        assert_eq!(msg.title, "Stream World of Warships");
        assert!(msg.body.contains("15 minutes"));
        assert!(msg.body.contains("Batailles navales"));
        assert_eq!(msg.attribution, "Date : 17/12/2026 — Heure : 17h00");
    }

    #[test]
    fn formats_exact_time_and_missed_notification() {
        let settings = Settings::default();
        let starts = crate::services::EventService::parse_local_datetime(
            &settings,
            "2026-12-17",
            "17:00",
        )
        .unwrap();
        let event = Event::new("Réunion", "", starts, None);
        let reminder = Reminder::new(event.id, 0);
        let payload = NotificationPayload {
            trigger_at: starts,
            event,
            reminder,
            is_missed: true,
        };

        let msg = NotificationMessage::from_payload(&payload, &settings);
        assert_eq!(
            msg.body,
            "[Rappel manqué] L'événement commence maintenant !"
        );
    }
}

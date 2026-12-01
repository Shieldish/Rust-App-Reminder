use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use rusqlite::Connection;
use tokio::sync::watch;
use tracing::{error, info, warn};
use uuid::Uuid;

use crate::database::{Database, EventRepository};
use crate::models::{Event, MissedReminderPolicy, Reminder, Settings};

/// Fenêtre de tolérance par défaut (en secondes) avant qu'un rappel soit considéré comme manqué.
pub const DEFAULT_GRACE_WINDOW_SECS: i64 = 120;

/// Données transmises au système de notification lorsqu'un rappel arrive à échéance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationPayload {
    pub event: Event,
    pub reminder: Reminder,
    pub trigger_at: DateTime<Utc>,
    pub is_missed: bool,
}

/// Abstraction d'envoi de notification pour découpler le scheduler de Windows Toast.
pub trait Notifier: Send + Sync {
    fn notify(&self, payload: &NotificationPayload) -> Result<()>;
}

/// Résumé d'un cycle de vérification du scheduler.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DispatchReport {
    pub sent: usize,
    pub skipped_missed: usize,
    pub failed: usize,
}

/// Planificateur de rappels résistant aux redémarrages et aux doublons.
pub struct ReminderScheduler;

impl ReminderScheduler {
    /// Vérifie tous les rappels en attente par rapport à `now`, envoie ceux arrivés à échéance,
    /// applique la politique des rappels manqués et persiste l'état dans SQLite.
    pub fn check_and_dispatch(
        conn: &Connection,
        settings: &Settings,
        notifier: &dyn Notifier,
        now: DateTime<Utc>,
        grace_window: Duration,
    ) -> Result<DispatchReport> {
        let mut report = DispatchReport::default();

        if !settings.notifications_enabled {
            return Ok(report);
        }

        let repo = EventRepository::new(conn);
        let pending = repo.list_pending_reminders()?;
        let missed_cutoff = now - grace_window;

        let mut on_time: Vec<(Event, Reminder, DateTime<Utc>)> = Vec::new();
        let mut missed_by_event: HashMap<Uuid, Vec<(Event, Reminder, DateTime<Utc>)>> =
            HashMap::new();

        for (event, reminder) in pending {
            let trigger_at = reminder.trigger_at(event.starts_at);
            if trigger_at > now {
                continue;
            }

            if trigger_at >= missed_cutoff {
                on_time.push((event, reminder, trigger_at));
            } else {
                missed_by_event
                    .entry(event.id)
                    .or_default()
                    .push((event, reminder, trigger_at));
            }
        }

        // 1. Traitement des rappels manqués (ex: PC éteint)
        for (_event_id, mut group) in missed_by_event {
            // Trier du plus ancien au plus récent
            group.sort_by_key(|(_, _, trigger_at)| *trigger_at);

            match settings.missed_reminder_policy {
                MissedReminderPolicy::Ignore => {
                    for (_, reminder, _) in group {
                        if repo.mark_reminder_notified(reminder.id, now)? {
                            report.skipped_missed += 1;
                        }
                    }
                }
                MissedReminderPolicy::NotifyLatest => {
                    let latest = group.pop();
                    for (_, reminder, _) in group {
                        if repo.mark_reminder_notified(reminder.id, now)? {
                            report.skipped_missed += 1;
                        }
                    }
                    if let Some((event, reminder, trigger_at)) = latest {
                        Self::dispatch_one(
                            &repo,
                            notifier,
                            event,
                            reminder,
                            trigger_at,
                            true,
                            now,
                            &mut report,
                        )?;
                    }
                }
                MissedReminderPolicy::NotifyAll => {
                    for (event, reminder, trigger_at) in group {
                        Self::dispatch_one(
                            &repo,
                            notifier,
                            event,
                            reminder,
                            trigger_at,
                            true,
                            now,
                            &mut report,
                        )?;
                    }
                }
            }
        }

        // 2. Traitement des rappels à l'heure
        on_time.sort_by_key(|(_, _, trigger_at)| *trigger_at);
        for (event, reminder, trigger_at) in on_time {
            Self::dispatch_one(
                &repo,
                notifier,
                event,
                reminder,
                trigger_at,
                false,
                now,
                &mut report,
            )?;
        }

        Ok(report)
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_one(
        repo: &EventRepository<'_>,
        notifier: &dyn Notifier,
        event: Event,
        reminder: Reminder,
        trigger_at: DateTime<Utc>,
        is_missed: bool,
        now: DateTime<Utc>,
        report: &mut DispatchReport,
    ) -> Result<()> {
        let reminder_id = reminder.id;
        let payload = NotificationPayload {
            event,
            reminder,
            trigger_at,
            is_missed,
        };

        match notifier.notify(&payload) {
            Ok(()) => {
                if repo.mark_reminder_notified(reminder_id, now)? {
                    report.sent += 1;
                    info!(
                        event_title = %payload.event.title,
                        minutes_before = payload.reminder.minutes_before,
                        is_missed,
                        "Notification de rappel envoyée"
                    );
                }
            }
            Err(err) => {
                report.failed += 1;
                error!(
                    reminder_id,
                    error = %err,
                    "Échec de l'envoi de la notification"
                );
            }
        }

        Ok(())
    }

    /// Boucle asynchrone périodique du scheduler (s'arrête proprement via `shutdown_rx`).
    pub async fn run_loop(
        db: Arc<Mutex<Database>>,
        settings: Arc<Mutex<Settings>>,
        notifier: Arc<dyn Notifier>,
        poll_interval: StdDuration,
        mut shutdown_rx: watch::Receiver<bool>,
    ) {
        let mut ticker = tokio::time::interval(poll_interval);
        let grace = Duration::seconds(DEFAULT_GRACE_WINDOW_SECS);

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let current_settings = match settings.lock() {
                        Ok(guard) => guard.clone(),
                        Err(e) => {
                            warn!(error = %e, "Verrou settings empoisonné");
                            continue;
                        }
                    };

                    let result = {
                        match db.lock() {
                            Ok(db_guard) => Self::check_and_dispatch(
                                db_guard.conn(),
                                &current_settings,
                                notifier.as_ref(),
                                Utc::now(),
                                grace,
                            ),
                            Err(e) => {
                                warn!(error = %e, "Verrou database empoisonné");
                                continue;
                            }
                        }
                    };

                    if let Err(err) = result {
                        error!(error = %err, "Erreur lors du cycle du scheduler");
                    }
                }
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        info!("Arrêt du ReminderScheduler");
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DEFAULT_REMINDER_MINUTES;
    use crate::services::EventService;

    #[derive(Default)]
    struct MockNotifier {
        sent: Mutex<Vec<(String, i32, bool)>>,
    }

    impl MockNotifier {
        fn take_sent(&self) -> Vec<(String, i32, bool)> {
            std::mem::take(&mut *self.sent.lock().unwrap())
        }
    }

    impl Notifier for MockNotifier {
        fn notify(&self, payload: &NotificationPayload) -> Result<()> {
            self.sent.lock().unwrap().push((
                payload.event.title.clone(),
                payload.reminder.minutes_before,
                payload.is_missed,
            ));
            Ok(())
        }
    }

    #[test]
    fn triggers_reminders_at_due_times_without_duplicates() {
        let db = Database::open_in_memory().unwrap();
        let settings = Settings::default();
        let service = EventService::new(db.conn());
        let notifier = MockNotifier::default();
        let grace = Duration::seconds(DEFAULT_GRACE_WINDOW_SECS);

        let starts = EventService::parse_local_datetime(&settings, "2026-12-17", "17:00").unwrap();
        service
            .create_event("Stream WoWS", "", starts, None, Some(DEFAULT_REMINDER_MINUTES), &settings)
            .unwrap();

        // T-20 min : aucun rappel dû
        let t_minus_20 = starts - Duration::minutes(20);
        let r0 = ReminderScheduler::check_and_dispatch(db.conn(), &settings, &notifier, t_minus_20, grace).unwrap();
        assert_eq!(r0.sent, 0);
        assert!(notifier.take_sent().is_empty());

        // T-15 min : premier rappel dû
        let t_minus_15 = starts - Duration::minutes(15);
        let r1 = ReminderScheduler::check_and_dispatch(db.conn(), &settings, &notifier, t_minus_15, grace).unwrap();
        assert_eq!(r1.sent, 1);
        assert_eq!(notifier.take_sent(), vec![("Stream WoWS".into(), 15, false)]);

        // Deuxième passage immédiat (ou après redémarrage) : pas de doublon !
        let r1_dup = ReminderScheduler::check_and_dispatch(db.conn(), &settings, &notifier, t_minus_15 + Duration::seconds(30), grace).unwrap();
        assert_eq!(r1_dup.sent, 0);
        assert!(notifier.take_sent().is_empty());

        // T-10 min, T-5 min, T-0 min
        for min in [10, 5, 0] {
            let t = starts - Duration::minutes(min);
            let r = ReminderScheduler::check_and_dispatch(db.conn(), &settings, &notifier, t, grace).unwrap();
            assert_eq!(r.sent, 1);
            assert_eq!(notifier.take_sent(), vec![("Stream WoWS".into(), min as i32, false)]);
        }

        // Plus aucun rappel en attente
        assert!(service.pending_notifications().unwrap().is_empty());
    }

    #[test]
    fn missed_reminders_policy_after_restart() {
        let db = Database::open_in_memory().unwrap();
        let mut settings = Settings::default();
        let service = EventService::new(db.conn());
        let notifier = MockNotifier::default();
        let grace = Duration::seconds(DEFAULT_GRACE_WINDOW_SECS);

        let starts = EventService::parse_local_datetime(&settings, "2026-12-17", "17:00").unwrap();
        service
            .create_event("Stream Manqué", "", starts, None, Some(&[15, 10, 5]), &settings)
            .unwrap();

        // L'application démarre à 16:59 (les rappels 15, 10 et 5 min sont tous passés de > 2 min)
        let restart_time = starts - Duration::minutes(1);

        // Politique Ignore (par défaut) : rien envoyé, tous marqués comme traités
        let report_ignore = ReminderScheduler::check_and_dispatch(
            db.conn(),
            &settings,
            &notifier,
            restart_time,
            grace,
        )
        .unwrap();
        assert_eq!(report_ignore.sent, 0);
        assert_eq!(report_ignore.skipped_missed, 3);
        assert!(notifier.take_sent().is_empty());

        // Politique NotifyLatest sur un second événement
        settings.missed_reminder_policy = MissedReminderPolicy::NotifyLatest;
        service
            .create_event("Stream Latest", "", starts, None, Some(&[15, 10, 5]), &settings)
            .unwrap();

        let report_latest = ReminderScheduler::check_and_dispatch(
            db.conn(),
            &settings,
            &notifier,
            restart_time,
            grace,
        )
        .unwrap();
        assert_eq!(report_latest.sent, 1);
        assert_eq!(report_latest.skipped_missed, 2);
        assert_eq!(
            notifier.take_sent(),
            vec![("Stream Latest".into(), 5, true)]
        );
    }
}

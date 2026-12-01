use std::collections::HashSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use rusqlite::Connection;

use crate::database::EventRepository;
use crate::models::{Event, Settings};
use crate::services::EventService;

/// Événement extrait d'un fichier iCalendar `.ics`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedIcsEvent {
    pub title: String,
    pub description: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: Option<DateTime<Utc>>,
}

/// Résumé d'une opération d'importation ICS.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct IcsImportReport {
    pub imported: usize,
    pub skipped_duplicates: usize,
    pub errors: Vec<String>,
}

/// Service d'import et d'export au format iCalendar (`.ics`, RFC 5545).
pub struct IcsService;

impl IcsService {
    /// Parse le contenu texte d'un fichier `.ics` et retourne les événements trouvés.
    pub fn parse_ics(content: &str, settings: &Settings) -> Result<Vec<ParsedIcsEvent>> {
        let unfolded = unfold_lines(content);
        let mut events = Vec::new();
        let mut in_vevent = false;

        let mut summary: Option<String> = None;
        let mut description = String::new();
        let mut dtstart: Option<DateTime<Utc>> = None;
        let mut dtend: Option<DateTime<Utc>> = None;

        for line in unfolded {
            let trimmed = line.trim();
            if trimmed.eq_ignore_ascii_case("BEGIN:VEVENT") {
                in_vevent = true;
                summary = None;
                description.clear();
                dtstart = None;
                dtend = None;
                continue;
            }

            if trimmed.eq_ignore_ascii_case("END:VEVENT") {
                if in_vevent {
                    in_vevent = false;
                    if let (Some(title), Some(starts_at)) = (summary.take(), dtstart.take()) {
                        let clean_title = title.trim().to_string();
                        if !clean_title.is_empty() {
                            events.push(ParsedIcsEvent {
                                title: clean_title,
                                description: description.trim().to_string(),
                                starts_at,
                                ends_at: dtend.take().filter(|end| *end >= starts_at),
                            });
                        }
                    }
                }
                continue;
            }

            if !in_vevent {
                continue;
            }

            let Some((raw_prop, raw_value)) = trimmed.split_once(':') else {
                continue;
            };

            let mut prop_parts = raw_prop.split(';');
            let prop_name = prop_parts.next().unwrap_or("").to_ascii_uppercase();
            let params: Vec<&str> = prop_parts.collect();

            match prop_name.as_str() {
                "SUMMARY" => {
                    summary = Some(unescape_ics_text(raw_value));
                }
                "DESCRIPTION" => {
                    description = unescape_ics_text(raw_value);
                }
                "DTSTART" => {
                    dtstart = Some(parse_ics_datetime(raw_value, &params, settings)?);
                }
                "DTEND" => {
                    dtend = Some(parse_ics_datetime(raw_value, &params, settings)?);
                }
                _ => {}
            }
        }

        Ok(events)
    }

    /// Importe les événements d'un fichier `.ics` dans SQLite en évitant les doublons.
    pub fn import_from_file(
        conn: &Connection,
        path: &Path,
        settings: &Settings,
    ) -> Result<IcsImportReport> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Impossible de lire le fichier ICS {:?}", path))?;
        Self::import_from_str(conn, &content, settings)
    }

    /// Importe les événements depuis une chaîne ICS en évitant les doublons `(titre, starts_at)`.
    pub fn import_from_str(
        conn: &Connection,
        content: &str,
        settings: &Settings,
    ) -> Result<IcsImportReport> {
        let parsed = Self::parse_ics(content, settings)?;
        let repo = EventRepository::new(conn);
        let existing = repo.list_all()?;

        let mut known: HashSet<(String, i64)> = existing
            .into_iter()
            .map(|e| (e.title.trim().to_lowercase(), e.starts_at.timestamp()))
            .collect();

        let service = EventService::new(conn);
        let mut report = IcsImportReport::default();

        for item in parsed {
            let key = (item.title.to_lowercase(), item.starts_at.timestamp());
            if known.contains(&key) {
                report.skipped_duplicates += 1;
                continue;
            }

            match service.create_event(
                &item.title,
                &item.description,
                item.starts_at,
                item.ends_at,
                None,
                settings,
            ) {
                Ok(_) => {
                    known.insert(key);
                    report.imported += 1;
                }
                Err(err) => {
                    report
                        .errors
                        .push(format!("'{}': {}", item.title, err));
                }
            }
        }

        Ok(report)
    }

    /// Sérialise une liste d'événements au format iCalendar `.ics` (timestamps UTC).
    pub fn export_events(events: &[Event]) -> String {
        let mut out = String::new();
        out.push_str("BEGIN:VCALENDAR\r\n");
        out.push_str("VERSION:2.0\r\n");
        out.push_str("PRODID:-//StreamAlert//StreamAlert//FR\r\n");
        out.push_str("CALSCALE:GREGORIAN\r\n");

        let dtstamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();

        for ev in events {
            out.push_str("BEGIN:VEVENT\r\n");
            out.push_str(&format!("UID:{}@streamalert.local\r\n", ev.id));
            out.push_str(&format!("DTSTAMP:{}\r\n", dtstamp));
            out.push_str(&format!(
                "DTSTART:{}\r\n",
                ev.starts_at.format("%Y%m%dT%H%M%SZ")
            ));
            if let Some(ends) = ev.ends_at {
                out.push_str(&format!("DTEND:{}\r\n", ends.format("%Y%m%dT%H%M%SZ")));
            }
            out.push_str(&format!("SUMMARY:{}\r\n", escape_ics_text(&ev.title)));
            if !ev.description.trim().is_empty() {
                out.push_str(&format!(
                    "DESCRIPTION:{}\r\n",
                    escape_ics_text(&ev.description)
                ));
            }
            out.push_str("END:VEVENT\r\n");
        }

        out.push_str("END:VCALENDAR\r\n");
        out
    }

    /// Exporte une liste d'événements vers un fichier `.ics`.
    pub fn export_to_file(path: &Path, events: &[Event]) -> Result<()> {
        let content = Self::export_events(events);
        fs::write(path, content)
            .with_context(|| format!("Impossible d'écrire le fichier ICS {:?}", path))
    }
}

fn unfold_lines(content: &str) -> Vec<String> {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();

    for raw in normalized.split('\n') {
        if (raw.starts_with(' ') || raw.starts_with('\t'))
            && let Some(prev) = lines.last_mut()
        {
            prev.push_str(&raw[1..]);
            continue;
        }
        lines.push(raw.to_string());
    }

    lines
}

fn parse_ics_datetime(
    value: &str,
    params: &[&str],
    settings: &Settings,
) -> Result<DateTime<Utc>> {
    let val = value.trim();

    if let Some(stripped) = val.strip_suffix('Z') {
        let naive = NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M%S")
            .with_context(|| format!("Date UTC ICS invalide: '{}'", val))?;
        return Ok(Utc.from_utc_datetime(&naive));
    }

    // Recherche d'un paramètre TZID=...
    let tzid = params.iter().find_map(|p| {
        let (k, v) = p.split_once('=')?;
        if k.eq_ignore_ascii_case("TZID") {
            Some(v.trim_matches('"'))
        } else {
            None
        }
    });

    if val.len() == 8 && val.chars().all(|c| c.is_ascii_digit()) {
        let date = NaiveDate::parse_from_str(val, "%Y%m%d")
            .with_context(|| format!("Date ICS invalide: '{}'", val))?;
        let naive = date.and_hms_opt(0, 0, 0).expect("valid midnight");
        return resolve_naive_with_tz(naive, tzid, settings);
    }

    let naive = NaiveDateTime::parse_from_str(val, "%Y%m%dT%H%M%S")
        .with_context(|| format!("Date/heure ICS invalide: '{}'", val))?;
    resolve_naive_with_tz(naive, tzid, settings)
}

fn resolve_naive_with_tz(
    naive: NaiveDateTime,
    tzid: Option<&str>,
    settings: &Settings,
) -> Result<DateTime<Utc>> {
    if let Some(tz_name) = tzid {
        if let Ok(tz) = tz_name.parse::<Tz>() {
            return tz
                .from_local_datetime(&naive)
                .earliest()
                .map(|dt| dt.with_timezone(&Utc))
                .ok_or_else(|| anyhow::anyhow!("Date ambiguë dans le fuseau {}", tz_name));
        }
        bail!("Fuseau horaire ICS inconnu: '{}'", tz_name);
    }

    settings
        .local_naive_to_utc(naive)
        .ok_or_else(|| anyhow::anyhow!("Impossible de convertir la date locale ICS"))
}

fn unescape_ics_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape_ics_text(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('\r', "")
        .replace('\n', "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;

    #[test]
    fn parse_ics_with_timezones_and_unfolding() {
        let settings = Settings::default(); // Africa/Lome (UTC+0)
        let ics = "\
BEGIN:VCALENDAR\r
VERSION:2.0\r
BEGIN:VEVENT\r
DTSTART:20261217T170000Z\r
DTEND:20261217T200000Z\r
SUMMARY:Stream World of Warships\\, Édition Noël\r
DESCRIPTION:Tournoi communautaire\r
  sur Twitch\r
END:VEVENT\r
BEGIN:VEVENT\r
DTSTART;TZID=Europe/Paris:20261218T190000\r
SUMMARY:Réunion Paris\r
END:VEVENT\r
END:VCALENDAR\r
";

        let parsed = IcsService::parse_ics(ics, &settings).unwrap();
        assert_eq!(parsed.len(), 2);

        assert_eq!(parsed[0].title, "Stream World of Warships, Édition Noël");
        assert_eq!(parsed[0].description, "Tournoi communautaire sur Twitch");
        assert_eq!(
            settings.format_datetime(parsed[0].starts_at, "%Y-%m-%d %H:%M"),
            "2026-12-17 17:00"
        );

        // 19h00 Europe/Paris en décembre (UTC+1) = 18h00 UTC = 18h00 Africa/Lome
        assert_eq!(parsed[1].title, "Réunion Paris");
        assert_eq!(
            settings.format_datetime(parsed[1].starts_at, "%Y-%m-%d %H:%M"),
            "2026-12-18 18:00"
        );
    }

    #[test]
    fn import_deduplicates_and_roundtrips_export() {
        let db = Database::open_in_memory().unwrap();
        let settings = Settings::default();

        let ics = "\
BEGIN:VCALENDAR\r
VERSION:2.0\r
BEGIN:VEVENT\r
DTSTART:20261217T170000Z\r
SUMMARY:Stream WoWS\r
DESCRIPTION:Session du soir\r
END:VEVENT\r
BEGIN:VEVENT\r
DTSTART:20261217T170000Z\r
SUMMARY:Stream WoWS\r
END:VEVENT\r
END:VCALENDAR\r
";

        let r1 = IcsService::import_from_str(db.conn(), ics, &settings).unwrap();
        assert_eq!(r1.imported, 1);
        assert_eq!(r1.skipped_duplicates, 1);

        // Réimport du même fichier : 0 importé, 2 doublons ignorés
        let r2 = IcsService::import_from_str(db.conn(), ics, &settings).unwrap();
        assert_eq!(r2.imported, 0);
        assert_eq!(r2.skipped_duplicates, 2);

        // Export puis réimport sur une base vierge
        let all = EventRepository::new(db.conn()).list_all().unwrap();
        let exported = IcsService::export_events(&all);

        let db2 = Database::open_in_memory().unwrap();
        let r3 = IcsService::import_from_str(db2.conn(), &exported, &settings).unwrap();
        assert_eq!(r3.imported, 1);
        assert_eq!(r3.skipped_duplicates, 0);
    }
}

use serde::{Deserialize, Serialize};
use chrono::TimeZone;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub icon: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: i64,
    pub category_id: i64,
    pub session_name: String,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: i64,
    pub note_markdown: String,
}

/// Input for a manual session that the user finished outside of the app.
#[derive(Debug, Clone, Default)]
pub struct NewSessionInput {
    pub category_id: Option<i64>,
    pub session_name: String,
    pub date: Option<chrono::NaiveDate>,
    pub start_time: String,
    pub duration: String,
    /// The ids of the tags that mark this session.
    pub tag_ids: Vec<i64>,
}

/// A label that can mark one session, like "visual novel".
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub created_at: String,
}

impl NewSessionInput {
    /// Builds the RFC 3339 start/end timestamps and the duration in seconds.
    pub fn compute_times(&self) -> Option<(String, String, i64)> {
        let date = self.date?;
        let (start_hour, start_minute) = parse_hh_mm(&self.start_time)?;
        let duration = parse_duration_seconds(&self.duration)?;
        if duration <= 0 {
            return None;
        }

        let naive = date.and_time(chrono::NaiveTime::from_hms_opt(start_hour, start_minute, 0)?);
        let start_local = chrono::Local
            .from_local_datetime(&naive)
            .earliest()?;
        let end_local = start_local + chrono::Duration::seconds(duration);

        Some((
            start_local.to_rfc3339(),
            end_local.to_rfc3339(),
            duration,
        ))
    }
}

fn parse_hh_mm(raw: &str) -> Option<(u32, u32)> {
    let mut parts = raw.trim().split(':');
    let hour: u32 = parts.next()?.trim().parse().ok()?;
    let minute: u32 = parts.next()?.trim().parse().ok()?;
    if parts.next().is_some() || hour > 23 || minute > 59 {
        return None;
    }
    Some((hour, minute))
}

/// Accepts "MM:SS" or "H:MM:SS".
pub fn parse_duration_seconds(raw: &str) -> Option<i64> {
    let parts: Vec<&str> = raw.trim().split(':').collect();
    let numbers: Vec<i64> = parts
        .iter()
        .map(|part| part.trim().parse::<i64>().ok())
        .collect::<Option<Vec<_>>>()?;

    let seconds = match numbers.len() {
        2 => numbers[0] * 60 + numbers[1],
        3 => numbers[0] * 3600 + numbers[1] * 60 + numbers[2],
        _ => return None,
    };
    Some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mm_ss() {
        assert_eq!(parse_duration_seconds("45:30"), Some(2730));
    }

    #[test]
    fn parses_h_mm_ss() {
        assert_eq!(parse_duration_seconds("2:05:07"), Some(7507));
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(parse_duration_seconds("abc"), None);
        assert_eq!(parse_duration_seconds("1:2:3:4"), None);
    }

    #[test]
    fn computes_times_for_valid_input() {
        let input = NewSessionInput {
            category_id: Some(1),
            date: chrono::NaiveDate::from_ymd_opt(2026, 8, 28),
            start_time: "10:30".to_string(),
            duration: "01:15:00".to_string(),
            ..Default::default()
        };
        let (start, end, seconds) = input.compute_times().expect("valid times");
        assert_eq!(seconds, 4500);
        assert!(start.contains("T10:30:00"));
        assert!(end.contains("T11:45:00"));
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportPackage {
    pub categories: Vec<Category>,
    pub sessions: Vec<Session>,
}

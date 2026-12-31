//! Capture time: when, in local wall-clock time and as an instant, a photo was taken.
//!
//! Trips are built from local days, so the wall-clock time where the photo was taken matters
//! more than the instant. EXIF `DateTimeOriginal` plus `OffsetTimeOriginal` gives both. Without
//! an offset, the wall-clock time is still right but the instant is a guess. Device-reported
//! dates are the last resort: they're expressed in the importing machine's time zone.

use chrono::{DateTime, FixedOffset, NaiveDateTime, Offset, TimeZone, Utc};
use serde::Serialize;

/// Where a capture time came from, from most to least reliable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeSource {
    /// EXIF date with its UTC offset: exact wall-clock time and instant.
    ExifWithOffset,
    /// EXIF date without an offset: right wall-clock time, estimated instant.
    ExifLocal,
    /// Date reported by the device, in the importing machine's time zone.
    Device,
}

impl TimeSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ExifWithOffset => "exif_with_offset",
            Self::ExifLocal => "exif_local",
            Self::Device => "device",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureTime {
    /// Wall-clock time where the photo was taken.
    pub local: NaiveDateTime,
    /// UTC offset at capture, in minutes, when known.
    pub offset_minutes: Option<i32>,
    /// Best estimate of the instant.
    pub utc: DateTime<Utc>,
    pub source: TimeSource,
}

/// Parses EXIF's `YYYY:MM:DD HH:MM:SS`.
pub fn parse_exif_datetime(value: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(value.trim(), "%Y:%m:%d %H:%M:%S").ok()
}

/// Parses EXIF's `OffsetTimeOriginal` (`+02:00`, `-03:00`) into minutes.
pub fn parse_exif_offset(value: &str) -> Option<i32> {
    let value = value.trim();
    if value == "Z" {
        return Some(0);
    }
    let (sign, rest) = match value.chars().next()? {
        '+' => (1, &value[1..]),
        '-' => (-1, &value[1..]),
        _ => return None,
    };
    let (hours, minutes) = rest.split_once(':')?;
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = minutes.parse().ok()?;
    if hours > 14 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 60 + minutes))
}

/// Picks the most reliable capture time from what a source provides.
pub fn resolve(
    exif_original: Option<&str>,
    exif_offset: Option<&str>,
    device: Option<DateTime<FixedOffset>>,
) -> Option<CaptureTime> {
    let exif_local = exif_original.and_then(parse_exif_datetime);
    let offset = exif_offset.and_then(parse_exif_offset);
    match (exif_local, offset) {
        (Some(local), Some(minutes)) => {
            let zone = FixedOffset::east_opt(minutes * 60)?;
            let utc = zone
                .from_local_datetime(&local)
                .single()?
                .with_timezone(&Utc);
            Some(CaptureTime {
                local,
                offset_minutes: Some(minutes),
                utc,
                source: TimeSource::ExifWithOffset,
            })
        }
        (Some(local), None) => {
            // Without an offset, assume the zone the device date was reported in.
            let zone = device.map_or_else(|| Utc.fix(), |date| *date.offset());
            let utc = zone
                .from_local_datetime(&local)
                .single()?
                .with_timezone(&Utc);
            Some(CaptureTime {
                local,
                offset_minutes: None,
                utc,
                source: TimeSource::ExifLocal,
            })
        }
        (None, _) => device.map(|date| CaptureTime {
            local: date.naive_local(),
            offset_minutes: None,
            utc: date.with_timezone(&Utc),
            source: TimeSource::Device,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(value: &str) -> Option<DateTime<FixedOffset>> {
        Some(DateTime::parse_from_rfc3339(value).unwrap())
    }

    #[test]
    fn exif_with_offset_gives_local_time_and_instant() {
        let capture = resolve(
            Some("2025:07:14 18:22:31"),
            Some("+02:00"),
            device("2025-07-14T13:22:31-03:00"),
        )
        .unwrap();
        assert_eq!(capture.local.to_string(), "2025-07-14 18:22:31");
        assert_eq!(capture.offset_minutes, Some(120));
        assert_eq!(capture.utc.to_rfc3339(), "2025-07-14T16:22:31+00:00");
        assert_eq!(capture.source, TimeSource::ExifWithOffset);
    }

    #[test]
    fn exif_without_offset_keeps_wall_clock_and_estimates_instant() {
        let capture = resolve(
            Some("2026:01:03 22:00:00"),
            None,
            device("2026-01-03T22:00:00-03:00"),
        )
        .unwrap();
        assert_eq!(capture.local.to_string(), "2026-01-03 22:00:00");
        assert_eq!(capture.offset_minutes, None);
        assert_eq!(capture.utc.to_rfc3339(), "2026-01-04T01:00:00+00:00");
        assert_eq!(capture.source, TimeSource::ExifLocal);
    }

    #[test]
    fn device_date_is_the_last_resort() {
        let capture = resolve(None, Some("+01:00"), device("2026-03-01T09:30:00-03:00")).unwrap();
        assert_eq!(capture.local.to_string(), "2026-03-01 09:30:00");
        assert_eq!(capture.source, TimeSource::Device);
    }

    #[test]
    fn garbage_is_ignored() {
        assert_eq!(parse_exif_datetime("not a date"), None);
        assert_eq!(parse_exif_offset("+25:00"), None);
        assert_eq!(parse_exif_offset("0200"), None);
        assert_eq!(parse_exif_offset("-03:30"), Some(-210));
        assert!(resolve(Some("bad"), None, None).is_none());
    }
}

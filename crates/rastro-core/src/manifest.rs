//! Importing local files described by a manifest instead of read from a device.
//!
//! This is how demo and test libraries are built: a tab-separated file lists photos already
//! inside the library, with the capture time and place each one should have. A header line
//! and lines starting with `#` are ignored. Columns:
//!
//! ```text
//! file  thumbnail  local_time  utc_offset  lat  lon  width  height
//! originals/demo/lisbon-01.jpg  thumbnails/demo/lisbon-01.jpg  2025-09-05T10:12:00  +01:00  38.71  -9.14  1920  1440
//! ```
//!
//! Paths are relative to the library root. `thumbnail`, `utc_offset`, `lat` and `lon` may be
//! empty. The files become the assets' originals, so they can be edited and exported.

use chrono::NaiveDateTime;

use crate::capture;
use crate::catalog::ImportSummary;
use crate::error::{Error, Result};
use crate::library::Library;
use crate::model::{Camera, GeoPoint, MediaKind, SourceItem, SourceKind};

#[derive(Debug, Clone, PartialEq)]
pub struct ManifestEntry {
    pub file: String,
    pub thumbnail: Option<String>,
    pub local_time: NaiveDateTime,
    /// Like `+01:00`.
    pub utc_offset: Option<String>,
    pub location: Option<GeoPoint>,
    pub width: u32,
    pub height: u32,
}

/// External ID of the folder source that manifest imports belong to.
const SOURCE_ID: &str = "manifest";

pub fn parse(text: &str) -> Result<Vec<ManifestEntry>> {
    let mut entries = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let trimmed = line.trim_end_matches('\r');
        if trimmed.trim().is_empty() || trimmed.starts_with('#') || trimmed.starts_with("file\t") {
            continue;
        }
        let error = |message: &str| Error::Manifest {
            line: number,
            message: message.to_string(),
        };
        let columns: Vec<&str> = trimmed.split('\t').map(str::trim).collect();
        let [file, thumbnail, local_time, offset, lat, lon, width, height] = columns[..] else {
            return Err(error("expected 8 tab-separated columns"));
        };
        if !inside_library(file) {
            return Err(error("file must be a path inside the library"));
        }
        if !thumbnail.is_empty() && !inside_library(thumbnail) {
            return Err(error("thumbnail must be a path inside the library"));
        }
        let local_time = NaiveDateTime::parse_from_str(local_time, "%Y-%m-%dT%H:%M:%S")
            .map_err(|_| error("local_time must look like 2025-09-05T10:12:00"))?;
        let number_or_none = |value: &str, name: &str| -> Result<Option<f64>> {
            if value.is_empty() {
                Ok(None)
            } else {
                value
                    .parse::<f64>()
                    .map(Some)
                    .map_err(|_| error(&format!("{name} must be a number")))
            }
        };
        let location = match (number_or_none(lat, "lat")?, number_or_none(lon, "lon")?) {
            (Some(lat), Some(lon)) => {
                Some(GeoPoint::new(lat, lon, None).ok_or_else(|| error("lat/lon out of range"))?)
            }
            (None, None) => None,
            _ => return Err(error("give both lat and lon, or neither")),
        };
        let dimension = |value: &str| {
            value
                .parse::<u32>()
                .ok()
                .filter(|value| *value > 0)
                .ok_or_else(|| error("width and height must be positive integers"))
        };
        entries.push(ManifestEntry {
            file: file.to_string(),
            thumbnail: (!thumbnail.is_empty()).then(|| thumbnail.to_string()),
            local_time,
            utc_offset: (!offset.is_empty()).then(|| offset.to_string()),
            location,
            width: dimension(width)?,
            height: dimension(height)?,
        });
    }
    Ok(entries)
}

/// A relative path that stays inside the library root.
fn inside_library(path: &str) -> bool {
    !path.is_empty() && !path.starts_with('/') && !path.split('/').any(|part| part == "..")
}

/// Adds the entries to the catalog as photos from a folder source and records each file as
/// its asset's original. Importing the same manifest again updates the same assets.
pub fn import(library: &mut Library, entries: &[ManifestEntry]) -> Result<ImportSummary> {
    let source = library
        .catalog()
        .upsert_source(SourceKind::Folder, SOURCE_ID, "Manifest")?;
    let items: Vec<SourceItem> = entries
        .iter()
        .map(|entry| {
            let exif_time = entry.local_time.format("%Y:%m:%d %H:%M:%S").to_string();
            let size = std::fs::metadata(library.root().join(&entry.file))
                .map(|meta| meta.len())
                .unwrap_or(0);
            SourceItem {
                source_item_id: entry.file.clone(),
                file_name: entry
                    .file
                    .rsplit('/')
                    .next()
                    .unwrap_or(&entry.file)
                    .to_string(),
                source_path: entry.file.clone(),
                kind: MediaKind::Photo,
                size,
                width: entry.width,
                height: entry.height,
                duration_seconds: None,
                capture: capture::resolve(Some(&exif_time), entry.utc_offset.as_deref(), None),
                location: entry.location,
                camera: Camera::default(),
                group_hint: None,
                thumbnail: entry.thumbnail.clone(),
            }
        })
        .collect();
    let summary = library.catalog_mut().import(source, &items)?;
    for entry in entries {
        if let Some(resource) = library.catalog().resource_id(source, &entry.file)? {
            library.catalog().set_original_path(resource, &entry.file)?;
        }
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "file\tthumbnail\tlocal_time\tutc_offset\tlat\tlon\twidth\theight\n\
        # Lisbon\n\
        originals/demo/a.jpg\tthumbnails/demo/a.jpg\t2025-09-05T10:12:00\t+01:00\t38.71\t-9.14\t1920\t1440\n\
        originals/demo/b.jpg\t\t2025-09-06T18:00:00\t\t\t\t1440\t1920\n";

    #[test]
    fn parses_entries_and_skips_comments() {
        let entries = parse(SAMPLE).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0].thumbnail.as_deref(),
            Some("thumbnails/demo/a.jpg")
        );
        assert_eq!(entries[0].utc_offset.as_deref(), Some("+01:00"));
        assert!(entries[0].location.is_some());
        assert_eq!(entries[1].thumbnail, None);
        assert_eq!(entries[1].location, None);
        assert_eq!((entries[1].width, entries[1].height), (1440, 1920));
    }

    #[test]
    fn rejects_bad_lines_with_their_number() {
        let bad = [
            ("a.jpg\tt\t2025-09-05T10:12:00\t\t1\t2\t3", 1),
            ("../a.jpg\t\t2025-09-05T10:12:00\t\t\t\t1\t1", 1),
            ("a.jpg\t/tmp/t.jpg\t2025-09-05T10:12:00\t\t\t\t1\t1", 1),
            ("# c\na.jpg\t\t05/09/2025\t\t\t\t1\t1", 2),
            ("a.jpg\t\t2025-09-05T10:12:00\t\t38\t\t1\t1", 1),
            ("a.jpg\t\t2025-09-05T10:12:00\t\t\t\t0\t1", 1),
        ];
        for (text, expected) in bad {
            match parse(text) {
                Err(Error::Manifest { line, .. }) => assert_eq!(line, expected, "{text}"),
                other => panic!("{text}: {other:?}"),
            }
        }
    }

    #[test]
    fn imports_photos_with_their_originals() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::open(dir.path().join("RASTRO")).unwrap();
        let entries = parse(SAMPLE).unwrap();
        let summary = import(&mut library, &entries).unwrap();
        assert_eq!(summary.assets_created, 2);
        assert_eq!(import(&mut library, &entries).unwrap().assets_created, 0);

        let originals = library.catalog().originals(&[1, 2]).unwrap();
        let paths: Vec<Option<&str>> = originals
            .iter()
            .map(|original| original.original_path.as_deref())
            .collect();
        assert_eq!(
            paths,
            vec![Some("originals/demo/a.jpg"), Some("originals/demo/b.jpg")]
        );
        let stats = library.catalog().stats().unwrap();
        assert_eq!(
            (stats.photos, stats.with_location, stats.with_exact_time),
            (2, 1, 1)
        );
    }
}

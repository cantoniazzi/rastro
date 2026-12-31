//! Records printed by rastro-mac-helper, one JSON object per line.

use std::collections::BTreeMap;

use chrono::DateTime;
use rastro_core::capture;
use rastro_core::{Camera, GeoPoint, MediaKind, SourceItem};
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Record {
    Status {
        stage: String,
        message: String,
    },
    Device {
        name: String,
        product_kind: Option<String>,
        device_id: Option<String>,
        transport: Option<String>,
    },
    Progress {
        stage: String,
        percent: Option<f64>,
        items: Option<u64>,
        done: Option<u64>,
        total: Option<u64>,
    },
    Catalog {
        total: u64,
        selected: u64,
        undated: u64,
        per_month: BTreeMap<String, u64>,
        icloud_photos: bool,
    },
    Item(Box<ItemRecord>),
    Downloaded {
        id: String,
        path: String,
        size: u64,
        #[serde(default)]
        skipped: bool,
    },
    Missing {
        id: String,
    },
    DownloadError {
        id: String,
        message: String,
    },
    Rendered {
        out: String,
        width: u32,
        height: u32,
    },
    Done {
        items: Option<u64>,
        downloaded: Option<u64>,
        seconds: Option<f64>,
    },
    Error {
        code: String,
        message: String,
    },
    /// Records this build doesn't know yet, so newer helpers don't break older cores.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ItemRecord {
    pub id: String,
    pub name: Option<String>,
    pub path: String,
    pub kind: String,
    pub size: u64,
    pub width: u32,
    pub height: u32,
    pub captured_at: Option<String>,
    pub duration: Option<f64>,
    pub group_uuid: Option<String>,
    /// Absolute path of the thumbnail the helper wrote.
    pub thumb: Option<String>,
    pub thumb_error: Option<String>,
    pub meta: Option<Meta>,
    pub meta_error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Meta {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt: Option<f64>,
    pub exif_datetime_original: Option<String>,
    pub exif_offset: Option<String>,
    pub orientation: Option<u8>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
}

impl ItemRecord {
    /// Normalizes the record for the core. `thumbnail` is the thumbnail path relative to the
    /// library root. Returns `None` for files that are neither photos nor videos.
    pub fn to_source_item(&self, thumbnail: Option<String>) -> Option<SourceItem> {
        let kind = match self.kind.as_str() {
            "photo" => MediaKind::Photo,
            "video" => MediaKind::Video,
            _ => return None,
        };
        let meta = self.meta.clone().unwrap_or_default();
        let device_date = self
            .captured_at
            .as_deref()
            .and_then(|value| DateTime::parse_from_rfc3339(value).ok());
        let location = match (meta.lat, meta.lon) {
            (Some(lat), Some(lon)) => GeoPoint::new(lat, lon, meta.alt),
            _ => None,
        };
        let file_name = self
            .name
            .clone()
            .or_else(|| self.path.rsplit('/').next().map(str::to_string))
            .unwrap_or_default();
        Some(SourceItem {
            source_item_id: self.id.clone(),
            file_name,
            source_path: self.path.clone(),
            kind,
            size: self.size,
            width: self.width,
            height: self.height,
            duration_seconds: self.duration,
            capture: capture::resolve(
                meta.exif_datetime_original.as_deref(),
                meta.exif_offset.as_deref(),
                device_date,
            ),
            location,
            camera: Camera {
                make: meta.make,
                model: meta.model,
                lens: meta.lens,
            },
            group_hint: self.group_uuid.clone(),
            thumbnail,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: &str = r#"{"message":"Looking for a connected iPhone","stage":"searching","type":"status"}
{"device_id":"DEVICE-1","name":"Test iPhone","product_kind":"iPhone","transport":"ICTransportTypeUSB","type":"device"}
{"icloud_photos":true,"per_month":{"2025-07":2},"selected":2,"total":10,"type":"catalog","undated":0}
{"captured_at":"2025-07-14T13:22:31-03:00","group_uuid":"G1","height":4032,"id":"DCIM/100APPLE/IMG_0001.HEIC|1532118","kind":"photo","meta":{"exif_datetime_original":"2025:07:14 18:22:31","exif_offset":"+02:00","lat":48.8584,"lon":2.2945,"make":"Apple","model":"iPhone","orientation":6},"name":"IMG_0001.HEIC","path":"DCIM/100APPLE/IMG_0001.HEIC","size":1532118,"thumb":"/lib/thumbnails/x.jpg","type":"item","uti":"public.image","width":3024}
{"captured_at":"2025-07-14T13:22:31-03:00","duration":2.9,"height":1920,"id":"DCIM/100APPLE/IMG_0001.MOV|3000000","kind":"video","name":"IMG_0001.MOV","path":"DCIM/100APPLE/IMG_0001.MOV","size":3000000,"type":"item","uti":"public.movie","width":1080}
{"type":"something_new","whatever":1}
{"items":2,"seconds":1.5,"type":"done"}"#;

    #[test]
    fn parses_every_record_kind() {
        let records: Vec<Record> = LINES
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert!(
            matches!(records[1], Record::Device { ref device_id, .. } if device_id.as_deref() == Some("DEVICE-1"))
        );
        assert!(matches!(records[2], Record::Catalog { selected: 2, .. }));
        assert_eq!(records[5], Record::Unknown);
        assert!(matches!(records[6], Record::Done { items: Some(2), .. }));

        let Record::Item(photo) = &records[3] else {
            panic!("expected an item")
        };
        let item = photo
            .to_source_item(Some("thumbnails/x.jpg".into()))
            .unwrap();
        assert_eq!(item.kind, MediaKind::Photo);
        assert_eq!(item.group_hint.as_deref(), Some("G1"));
        let capture = item.capture.unwrap();
        assert_eq!(capture.local.to_string(), "2025-07-14 18:22:31");
        assert_eq!(capture.offset_minutes, Some(120));
        assert_eq!(item.location.map(|l| l.lat), Some(48.8584));
        assert_eq!(item.camera.make.as_deref(), Some("Apple"));

        let Record::Item(video) = &records[4] else {
            panic!("expected an item")
        };
        let item = video.to_source_item(None).unwrap();
        assert_eq!(item.kind, MediaKind::Video);
        assert_eq!(item.capture.unwrap().source, capture::TimeSource::Device);
    }
}

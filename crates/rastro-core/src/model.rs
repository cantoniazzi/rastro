//! Types shared between the core and platform adapters.

use crate::capture::CaptureTime;

/// Kinds of places media can be imported from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    /// An iPhone or iPad connected over USB.
    Iphone,
    /// Files already on disk, described by a manifest (see [`crate::manifest`]).
    Folder,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Iphone => "iphone",
            Self::Folder => "folder",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Photo,
    Video,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Photo => "photo",
            Self::Video => "video",
        }
    }
}

/// A point on Earth, in WGS 84 degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoPoint {
    pub lat: f64,
    pub lon: f64,
    pub alt: Option<f64>,
}

impl GeoPoint {
    /// Validates coordinates. Rejects out-of-range values and the `(0, 0)` placeholder some
    /// cameras write when they have no fix.
    pub fn new(lat: f64, lon: f64, alt: Option<f64>) -> Option<Self> {
        let valid = lat.is_finite()
            && lon.is_finite()
            && (-90.0..=90.0).contains(&lat)
            && (-180.0..=180.0).contains(&lon)
            && !(lat == 0.0 && lon == 0.0);
        valid.then_some(Self {
            lat,
            lon,
            alt: alt.filter(|value| value.is_finite()),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Camera {
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
}

/// One file as a source reports it, normalized by its platform adapter.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceItem {
    /// Identifier of the file inside its source, stable across sessions.
    pub source_item_id: String,
    pub file_name: String,
    /// Location inside the source, for example `DCIM/100APPLE/IMG_0001.HEIC`.
    pub source_path: String,
    pub kind: MediaKind,
    pub size: u64,
    /// Upright dimensions.
    pub width: u32,
    pub height: u32,
    pub duration_seconds: Option<f64>,
    pub capture: Option<CaptureTime>,
    pub location: Option<GeoPoint>,
    pub camera: Camera,
    /// Source-provided hint that ties files of one asset together, such as the UUID shared by
    /// a Live Photo's still and motion.
    pub group_hint: Option<String>,
    /// Thumbnail path relative to the library root.
    pub thumbnail: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::GeoPoint;

    #[test]
    fn geo_point_rejects_placeholders_and_out_of_range() {
        assert!(GeoPoint::new(0.0, 0.0, None).is_none());
        assert!(GeoPoint::new(91.0, 10.0, None).is_none());
        assert!(GeoPoint::new(10.0, f64::NAN, None).is_none());
        let point = GeoPoint::new(-34.6037, -58.3816, Some(f64::INFINITY)).unwrap();
        assert_eq!(point.alt, None);
    }
}

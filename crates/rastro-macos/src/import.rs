//! Importing from an iPhone, in two phases so callers can keep the catalog unlocked while the
//! slow part runs: [`scan_iphone`] talks to the device, [`ingest`] writes the catalog.

use std::path::Path;

use rastro_core::{ImportSummary, Library, SourceKind};

use crate::helper::{Error, Helper, ScanOptions};
use crate::protocol::{ItemRecord, Record};

/// What happens during a scan, for progress reporting.
#[derive(Debug, Clone, PartialEq)]
pub enum ScanEvent {
    /// A human-readable status, such as asking the user to unlock the phone.
    Status {
        stage: String,
        message: String,
    },
    Device {
        name: String,
    },
    /// How many items are in range out of everything on the device.
    Catalog {
        selected: u64,
        total: u64,
    },
    Progress {
        done: u64,
        total: u64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scan {
    pub device_name: String,
    /// Stable identifier of the device, used as the source's external ID.
    pub device_id: String,
    pub items: Vec<ItemRecord>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IngestReport {
    pub files: usize,
    /// Files that are neither photos nor videos.
    pub skipped: usize,
    pub thumbnail_errors: usize,
    pub metadata_errors: usize,
    pub summary: ImportSummary,
}

/// Lists the phone's media in range and writes thumbnails, reporting progress through
/// `on_event`. Nothing on the phone changes.
pub fn scan_iphone(
    helper: &Helper,
    options: &ScanOptions,
    mut on_event: impl FnMut(ScanEvent),
) -> Result<Scan, Error> {
    let mut stream = helper.scan(options)?;
    let mut device: Option<(String, String)> = None;
    let mut items = Vec::new();
    let mut expected = 0;
    for record in &mut stream {
        match record? {
            Record::Status { stage, message } => on_event(ScanEvent::Status { stage, message }),
            Record::Device {
                name, device_id, ..
            } => {
                on_event(ScanEvent::Device { name: name.clone() });
                let id = device_id.unwrap_or_else(|| name.clone());
                device = Some((name, id));
            }
            Record::Catalog {
                selected, total, ..
            } => {
                expected = selected;
                on_event(ScanEvent::Catalog { selected, total });
            }
            Record::Item(item) => {
                items.push(*item);
                let done = items.len() as u64;
                if done % 25 == 0 || done == expected {
                    on_event(ScanEvent::Progress {
                        done,
                        total: expected,
                    });
                }
            }
            Record::Error { code, message } => return Err(Error::Reported { code, message }),
            _ => {}
        }
    }
    stream.finish()?;
    let (device_name, device_id) = device.ok_or(Error::Reported {
        code: "no_device".into(),
        message: "The phone was never identified.".into(),
    })?;
    Ok(Scan {
        device_name,
        device_id,
        items,
    })
}

/// Writes a scan into the library's catalog.
pub fn ingest(library: &mut Library, scan: &Scan) -> rastro_core::Result<IngestReport> {
    let source =
        library
            .catalog()
            .upsert_source(SourceKind::Iphone, &scan.device_id, &scan.device_name)?;
    let mut report = IngestReport::default();
    let mut items = Vec::with_capacity(scan.items.len());
    for record in &scan.items {
        report.thumbnail_errors += usize::from(record.thumb_error.is_some());
        report.metadata_errors += usize::from(record.meta_error.is_some());
        let thumbnail = record
            .thumb
            .as_deref()
            .and_then(|path| library.relative_path(Path::new(path)));
        match record.to_source_item(thumbnail) {
            Some(item) => items.push(item),
            None => report.skipped += 1,
        }
    }
    report.files = items.len();
    report.summary = library.catalog_mut().import(source, &items)?;
    Ok(report)
}

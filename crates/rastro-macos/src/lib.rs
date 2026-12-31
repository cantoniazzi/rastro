//! macOS platform adapter for RASTRO.
//!
//! Drives `rastro-mac-helper`, the Swift CLI in `platform/macos/rastro-mac-helper`, and turns
//! its JSON-lines output into core types. See that folder's README for the protocol.

mod helper;
mod import;
mod media;
mod protocol;

pub use helper::{Error, Helper, RecordStream, ScanOptions};
pub use import::{IngestReport, Scan, ScanEvent, ingest, scan_iphone};
pub use media::{DownloadEvent, DownloadRequest, download_originals, render};
pub use protocol::{ItemRecord, Meta, Record};

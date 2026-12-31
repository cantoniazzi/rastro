//! macOS platform adapter for RASTRO.
//!
//! Drives `rastro-mac-helper`, the Swift CLI in `platform/macos/rastro-mac-helper`, and turns
//! its JSON-lines output into core types. See that folder's README for the protocol.

mod helper;
mod protocol;

pub use helper::{Error, Helper, RecordStream, ScanOptions};
pub use protocol::{ItemRecord, Meta, Record};

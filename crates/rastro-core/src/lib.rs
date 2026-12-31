//! Portable core of RASTRO.
//!
//! The core owns everything that doesn't depend on the operating system: the catalog, the
//! meaning of metadata (capture time, location), grouping files into assets and, later,
//! discovery, ranking and rendering. Platform adapters feed it normalized [`SourceItem`]s.

pub mod capture;
pub mod catalog;
pub mod discovery;
pub mod error;
pub mod geo;
mod group;
pub mod library;
pub mod model;

pub use catalog::{Catalog, ImportSummary, SourceId, Stats, StopRecord, TripAsset, TripRecord};
pub use error::{Error, Result};
pub use library::Library;
pub use model::{Camera, GeoPoint, MediaKind, SourceItem, SourceKind};

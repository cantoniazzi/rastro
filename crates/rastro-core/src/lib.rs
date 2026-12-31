//! Portable core of RASTRO.
//!
//! The core owns everything that doesn't depend on the operating system: the catalog, the
//! meaning of metadata (capture time, location), grouping files into assets, trip discovery,
//! carousels and edit recipes and, later, ranking. Platform adapters feed it normalized
//! [`SourceItem`]s and render the recipes it describes.

pub mod capture;
mod carousel;
pub mod catalog;
pub mod discovery;
pub mod edit;
pub mod error;
pub mod geo;
mod group;
pub mod library;
pub mod manifest;
pub mod model;

pub use carousel::{Carousel, CarouselItem, CarouselSummary, Original};
pub use catalog::{Catalog, ImportSummary, SourceId, Stats, StopRecord, TripAsset, TripRecord};
pub use error::{Error, Result};
pub use library::Library;
pub use model::{Camera, GeoPoint, MediaKind, SourceItem, SourceKind};

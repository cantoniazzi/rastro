//! RASTRO desktop app: the Tauri shell around rastro-core.
//!
//! Commands are thin: they lock the library, call the core and shape the result for the UI.
//! Talking to the phone is slow, so it runs on a blocking thread, reports progress through a
//! channel and leaves the catalog unlocked until the phone has been read.

mod carousels;
mod view;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

use rastro_core::Library;
use rastro_core::discovery::{self, Params};
use rastro_core::geo::Gazetteer;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::view::{Overview, TripDetail};

struct AppState {
    root: PathBuf,
    library: Mutex<Library>,
    gazetteer: OnceLock<Gazetteer>,
}

/// Commands fail with a message the UI can show as is.
type CommandResult<T> = Result<T, String>;

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl AppState {
    fn library(&self) -> CommandResult<MutexGuard<'_, Library>> {
        self.library
            .lock()
            .map_err(|_| "The library is unavailable after an earlier failure.".to_string())
    }

    /// Loads place names on first use; they take a moment and most sessions never need them.
    fn gazetteer(&self) -> CommandResult<&Gazetteer> {
        if let Some(gazetteer) = self.gazetteer.get() {
            return Ok(gazetteer);
        }
        let dir = std::env::var_os("RASTRO_GEODATA").map_or_else(
            || {
                PathBuf::from(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../data/geonames"
                ))
            },
            PathBuf::from,
        );
        let loaded = Gazetteer::load(&dir).map_err(|error| {
            format!("Place names aren't available ({error}). Run scripts/fetch-geonames.sh.")
        })?;
        Ok(self.gazetteer.get_or_init(|| loaded))
    }
}

#[tauri::command]
fn overview(state: State<'_, AppState>) -> CommandResult<Overview> {
    let library = state.library()?;
    let catalog = library.catalog();
    let stats = catalog.stats().map_err(message)?;
    let mut trips = Vec::new();
    for trip in catalog.trips().map_err(message)? {
        let assets = catalog.trip_assets(trip.id).map_err(message)?;
        trips.push(view::summarize(&state.root, &trip, &assets));
    }
    Ok(Overview {
        library: view::display_path(&state.root, std::env::home_dir().as_deref()),
        assets: stats.assets,
        photos: stats.photos + stats.live_photos,
        videos: stats.videos,
        with_location: stats.with_location,
        trips,
    })
}

#[tauri::command]
fn trip(state: State<'_, AppState>, id: i64) -> CommandResult<TripDetail> {
    let library = state.library()?;
    let catalog = library.catalog();
    let record = catalog
        .trips()
        .map_err(message)?
        .into_iter()
        .find(|trip| trip.id == id)
        .ok_or_else(|| "That trip no longer exists. Go back to refresh the list.".to_string())?;
    let assets = catalog.trip_assets(id).map_err(message)?;
    Ok(view::detail(&state.root, &record, &assets))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiscoverResult {
    named: usize,
    trips: usize,
}

fn run_discovery(state: &AppState, library: &mut Library) -> CommandResult<DiscoverResult> {
    let gazetteer = state.gazetteer()?;
    let summary =
        discovery::run(library.catalog_mut(), gazetteer, Params::default()).map_err(message)?;
    Ok(DiscoverResult {
        named: summary.named,
        trips: summary.trips,
    })
}

#[tauri::command]
fn discover(state: State<'_, AppState>) -> CommandResult<DiscoverResult> {
    let mut library = state.library()?;
    run_discovery(&state, &mut library)
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "only the macOS import sends progress")
)]
enum ImportEvent {
    Status { stage: String, message: String },
    Device { name: String },
    Catalog { selected: u64, total: u64 },
    Progress { done: u64, total: u64 },
    Saving,
    Discovering,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportResult {
    files: usize,
    new_assets: usize,
    trips: usize,
}

/// Imports from a connected iPhone, then finds trips again. `from` is `YYYY-MM-DD`.
#[tauri::command]
async fn import_iphone(
    app: AppHandle,
    from: Option<String>,
    on_event: Channel<ImportEvent>,
) -> CommandResult<ImportResult> {
    tauri::async_runtime::spawn_blocking(move || import_blocking(&app, from, &on_event))
        .await
        .map_err(message)?
}

#[cfg(target_os = "macos")]
fn import_blocking(
    app: &AppHandle,
    from: Option<String>,
    events: &Channel<ImportEvent>,
) -> CommandResult<ImportResult> {
    use rastro_macos::{Helper, ScanEvent, ScanOptions, ingest, scan_iphone};

    let state = app.state::<AppState>();
    let from = from
        .filter(|date| !date.is_empty())
        .map(|date| chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d"))
        .transpose()
        .map_err(|_| "The start date must look like 2025-01-01.".to_string())?;
    let helper = Helper::locate().map_err(message)?;
    let options = ScanOptions {
        from,
        thumbnails_dir: Some(state.root.join(Library::THUMBNAILS_DIR)),
        ..ScanOptions::default()
    };
    // Progress is best effort: if the window went away, keep importing anyway.
    let scan = scan_iphone(&helper, &options, |event| {
        let event = match event {
            ScanEvent::Status { stage, message } => ImportEvent::Status { stage, message },
            ScanEvent::Device { name } => ImportEvent::Device { name },
            ScanEvent::Catalog { selected, total } => ImportEvent::Catalog { selected, total },
            ScanEvent::Progress { done, total } => ImportEvent::Progress { done, total },
        };
        let _ = events.send(event);
    })
    .map_err(message)?;

    let _ = events.send(ImportEvent::Saving);
    let mut library = state.library()?;
    let report = ingest(&mut library, &scan).map_err(message)?;
    let _ = events.send(ImportEvent::Discovering);
    let discovered = run_discovery(&state, &mut library)?;
    Ok(ImportResult {
        files: report.files,
        new_assets: report.summary.assets_created,
        trips: discovered.trips,
    })
}

#[cfg(not(target_os = "macos"))]
fn import_blocking(
    _app: &AppHandle,
    _from: Option<String>,
    _events: &Channel<ImportEvent>,
) -> CommandResult<ImportResult> {
    Err("Importing from an iPhone only works on macOS for now.".into())
}

fn library_root() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("RASTRO_LIBRARY") {
        return Ok(PathBuf::from(path));
    }
    let home = std::env::home_dir().ok_or("Couldn't find your home folder.")?;
    Ok(home.join("Pictures").join("RASTRO"))
}

fn setup(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let root = library_root()?;
    let library = Library::open(&root)?;
    // The webview may load thumbnails and exports, never originals or the catalog.
    let scope = app.asset_protocol_scope();
    scope.allow_directory(library.thumbnails_dir(), true)?;
    scope.allow_directory(library.exports_dir(), true)?;
    app.manage(AppState {
        root,
        library: Mutex::new(library),
        gazetteer: OnceLock::new(),
    });
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .setup(|app| setup(app))
        .invoke_handler(tauri::generate_handler![
            overview,
            trip,
            discover,
            import_iphone,
            carousels::carousels,
            carousels::create_carousel,
            carousels::carousel,
            carousels::save_carousel,
            carousels::delete_carousel,
            carousels::export_carousel,
            carousels::reveal_export,
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("RASTRO couldn't start: {error}");
        std::process::exit(1);
    }
}

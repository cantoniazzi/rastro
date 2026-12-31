//! Carousel commands: create, edit and export posts.

use std::path::{Path, PathBuf};

use rastro_core::edit::Recipe;
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::view::{self, CarouselCard, CarouselDetail};
use crate::{AppState, CommandResult, message};

#[tauri::command]
pub fn carousels(state: State<'_, AppState>) -> CommandResult<Vec<CarouselCard>> {
    let library = state.library()?;
    let carousels = library.catalog().carousels().map_err(message)?;
    Ok(carousels
        .iter()
        .map(|carousel| view::carousel_card(&state.root, carousel))
        .collect())
}

#[tauri::command]
pub fn create_carousel(
    state: State<'_, AppState>,
    name: String,
    asset_ids: Vec<i64>,
) -> CommandResult<i64> {
    let mut library = state.library()?;
    library
        .catalog_mut()
        .create_carousel(name.trim(), &asset_ids)
        .map_err(message)
}

#[tauri::command]
pub fn carousel(state: State<'_, AppState>, id: i64) -> CommandResult<CarouselDetail> {
    let library = state.library()?;
    let carousel = library
        .catalog()
        .carousel(id)
        .map_err(message)?
        .ok_or_else(|| "That carousel no longer exists.".to_string())?;
    Ok(view::carousel_detail(&state.root, &carousel))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedItem {
    asset_id: i64,
    recipe: Recipe,
}

#[tauri::command]
pub fn save_carousel(
    state: State<'_, AppState>,
    id: i64,
    name: String,
    items: Vec<SavedItem>,
) -> CommandResult<()> {
    let items: Vec<(i64, Recipe)> = items
        .into_iter()
        .map(|item| (item.asset_id, item.recipe))
        .collect();
    let mut library = state.library()?;
    library
        .catalog_mut()
        .save_carousel(id, name.trim(), &items)
        .map_err(message)
}

#[tauri::command]
pub fn delete_carousel(state: State<'_, AppState>, id: i64) -> CommandResult<()> {
    let mut library = state.library()?;
    library.catalog_mut().delete_carousel(id).map_err(message)
}

/// Shows an export in Finder. Only paths inside the library's exports folder are accepted.
#[tauri::command]
pub fn reveal_export(state: State<'_, AppState>, path: String) -> CommandResult<()> {
    let exports = state.root.join(rastro_core::Library::EXPORTS_DIR);
    let path = PathBuf::from(path);
    let inside = path
        .canonicalize()
        .ok()
        .zip(exports.canonicalize().ok())
        .is_some_and(|(path, exports)| path.starts_with(exports));
    if !inside {
        return Err("Only exports can be shown in Finder.".into());
    }
    reveal(&path)
}

#[cfg(target_os = "macos")]
fn reveal(path: &Path) -> CommandResult<()> {
    std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .status()
        .map_err(message)
        .and_then(|status| {
            if status.success() {
                Ok(())
            } else {
                Err("Finder couldn't open the export.".into())
            }
        })
}

#[cfg(not(target_os = "macos"))]
fn reveal(_path: &Path) -> CommandResult<()> {
    Err("Showing exports is only supported on macOS for now.".into())
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "only the macOS export sends progress")
)]
pub enum ExportEvent {
    Status { message: String },
    Downloading { done: usize, total: usize },
    Rendering { done: usize, total: usize },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    folder: String,
    files: usize,
    /// Items that couldn't be exported, with the reason, for the user.
    problems: Vec<String>,
}

/// Downloads any originals the carousel still needs, then renders every item into
/// `exports/<carousel name>/01.jpg`, `02.jpg`, ... Videos are copied as they are.
#[tauri::command]
pub async fn export_carousel(
    app: AppHandle,
    id: i64,
    on_event: Channel<ExportEvent>,
) -> CommandResult<ExportResult> {
    tauri::async_runtime::spawn_blocking(move || export_blocking(&app, id, &on_event))
        .await
        .map_err(message)?
}

/// Removes files from an earlier export of the same carousel, so a shorter carousel doesn't
/// leave stale posts behind. Only RASTRO's numbered files are touched.
#[cfg(any(target_os = "macos", test))]
fn clear_previous_export(folder: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let numbered = name.split_once('.').is_some_and(|(stem, ext)| {
            stem.len() == 2
                && stem.chars().all(|c| c.is_ascii_digit())
                && ["jpg", "mov", "mp4", "m4v"].contains(&ext)
        });
        if numbered && entry.file_type()?.is_file() {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn export_blocking(
    app: &AppHandle,
    id: i64,
    events: &Channel<ExportEvent>,
) -> CommandResult<ExportResult> {
    use tauri::Manager;

    let state = app.state::<AppState>();
    let helper = rastro_macos::Helper::locate().map_err(message)?;
    // Progress is best effort: if the window went away, keep exporting anyway.
    run_export(&state, &helper, id, |event| {
        let _ = events.send(event);
    })
}

#[cfg(target_os = "macos")]
fn run_export(
    state: &AppState,
    helper: &rastro_macos::Helper,
    id: i64,
    send: impl Fn(ExportEvent),
) -> CommandResult<ExportResult> {
    use std::collections::HashMap;

    use rastro_core::{Library, edit};
    use rastro_macos::{DownloadEvent, DownloadRequest, download_originals, render};

    let root = state.root.clone();

    // Read what's needed, then let go of the catalog while the phone and the renderer work.
    let (carousel, originals) = {
        let library = state.library()?;
        let carousel = library
            .catalog()
            .carousel(id)
            .map_err(message)?
            .ok_or_else(|| "That carousel no longer exists.".to_string())?;
        let ids: Vec<i64> = carousel.items.iter().map(|item| item.asset_id).collect();
        let originals = library.catalog().originals(&ids).map_err(message)?;
        (carousel, originals)
    };
    if carousel.items.is_empty() {
        return Err("This carousel is empty.".into());
    }
    let mut local: HashMap<i64, PathBuf> = originals
        .iter()
        .filter_map(|original| {
            let path = root.join(original.original_path.as_deref()?);
            path.is_file().then_some((original.asset_id, path))
        })
        .collect();
    let mut problems = Vec::new();

    let missing: Vec<&rastro_core::Original> = originals
        .iter()
        .filter(|original| !local.contains_key(&original.asset_id))
        .collect();
    if !missing.is_empty() {
        send(ExportEvent::Status {
            message: format!(
                "Copying {} original{} from your iPhone…",
                missing.len(),
                if missing.len() == 1 { "" } else { "s" }
            ),
        });
        let requests: Vec<DownloadRequest> = missing
            .iter()
            .map(|original| DownloadRequest {
                id: original.source_item_id.clone(),
                save_as: format!("{}-{}", original.resource_id, original.file_name),
            })
            .collect();
        let by_source_id: HashMap<&str, &rastro_core::Original> = missing
            .iter()
            .map(|original| (original.source_item_id.as_str(), *original))
            .collect();
        let dest = root.join(Library::ORIGINALS_DIR);
        let total = requests.len();
        let mut done = 0;
        let mut saved: Vec<(i64, i64, PathBuf)> = Vec::new();
        let result = download_originals(helper, &requests, &dest, |event| match event {
            DownloadEvent::Status { message, .. } => {
                send(ExportEvent::Status { message });
            }
            DownloadEvent::Downloaded { id, path } => {
                if let Some(original) = by_source_id.get(id.as_str()) {
                    saved.push((original.asset_id, original.resource_id, path));
                }
                done += 1;
                send(ExportEvent::Downloading { done, total });
            }
            DownloadEvent::Missing { .. } => {
                done += 1;
                problems.push("A photo is no longer on the phone.".to_string());
            }
            DownloadEvent::Failed { message, .. } => {
                done += 1;
                problems.push(format!("A photo couldn't be copied: {message}"));
            }
        });
        // Keep what did arrive even if the session ended early.
        {
            let library = state.library()?;
            for (asset_id, resource_id, path) in saved {
                if let Some(relative) = library.relative_path(&path) {
                    library
                        .catalog()
                        .set_original_path(resource_id, &relative)
                        .map_err(message)?;
                }
                local.insert(asset_id, path);
            }
        }
        result.map_err(|error| {
            format!("Couldn't copy the originals from your iPhone. {error} Connect and unlock it, then try again.")
        })?;
    }

    let folder = root
        .join(Library::EXPORTS_DIR)
        .join(edit::export_folder_name(&carousel.name));
    std::fs::create_dir_all(&folder).map_err(message)?;
    clear_previous_export(&folder).map_err(message)?;

    let total = carousel.items.len();
    let mut files = 0;
    for (index, item) in carousel.items.iter().enumerate() {
        send(ExportEvent::Rendering { done: index, total });
        let Some(original) = local.get(&item.asset_id) else {
            problems.push(format!("Item {} has no original to export.", index + 1));
            continue;
        };
        let outcome = if item.kind == "video" {
            let extension = original
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("mov");
            let target = folder.join(edit::export_file_name(files, extension));
            std::fs::copy(original, target).map(|_| ()).map_err(message)
        } else {
            let target = folder.join(edit::export_file_name(files, "jpg"));
            render(helper, original, &target, &item.recipe.plan()).map_err(message)
        };
        match outcome {
            Ok(()) => files += 1,
            Err(error) => {
                problems.push(format!("Item {} couldn't be exported: {error}", index + 1))
            }
        }
    }
    send(ExportEvent::Rendering { done: total, total });

    Ok(ExportResult {
        folder: folder.to_string_lossy().into_owned(),
        files,
        problems,
    })
}

#[cfg(not(target_os = "macos"))]
fn export_blocking(
    _app: &AppHandle,
    _id: i64,
    _events: &Channel<ExportEvent>,
) -> CommandResult<ExportResult> {
    Err("Exporting is only supported on macOS for now.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small 24-bit BMP, which Core Image reads like any photo.
    #[cfg(target_os = "macos")]
    fn write_bmp(path: &Path, width: u32, height: u32) {
        let row = (width * 3).div_ceil(4) * 4;
        let size = row * height;
        let mut data = Vec::new();
        data.extend_from_slice(b"BM");
        data.extend_from_slice(&(54 + size).to_le_bytes());
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(&54u32.to_le_bytes());
        data.extend_from_slice(&40u32.to_le_bytes());
        data.extend_from_slice(&width.to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&24u16.to_le_bytes());
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(&size.to_le_bytes());
        data.extend_from_slice(&[0; 16]);
        for y in 0..height {
            for x in 0..width {
                data.extend_from_slice(&[(x * 6) as u8, (y * 8) as u8, 160]);
            }
            data.resize(data.len() + (row - width * 3) as usize, 0);
        }
        std::fs::write(path, data).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn exports_local_originals_as_numbered_posts() {
        use std::sync::{Mutex, OnceLock};

        use rastro_core::{Camera, Library, MediaKind, SourceItem, SourceKind};

        let helper = rastro_macos::Helper::locate().unwrap();
        let dir = std::env::temp_dir().join(format!("rastro-export-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("RASTRO");
        let mut library = Library::open(&root).unwrap();
        let source = library
            .catalog()
            .upsert_source(SourceKind::Iphone, "device", "Phone")
            .unwrap();
        let item = |id: &str, name: &str, kind| SourceItem {
            source_item_id: id.into(),
            file_name: name.into(),
            source_path: format!("DCIM/100APPLE/{name}"),
            kind,
            size: 10,
            width: 40,
            height: 30,
            duration_seconds: None,
            capture: None,
            location: None,
            camera: Camera::default(),
            group_hint: None,
            thumbnail: None,
        };
        library
            .catalog_mut()
            .import(
                source,
                &[
                    item("p1", "IMG_0001.BMP", MediaKind::Photo),
                    item("v1", "IMG_0002.MOV", MediaKind::Video),
                ],
            )
            .unwrap();
        let originals = library.catalog().originals(&[1, 2]).unwrap();
        let photo = originals.iter().find(|o| o.kind == "photo").unwrap();
        let video = originals.iter().find(|o| o.kind == "video").unwrap();
        write_bmp(&root.join("originals/IMG_0001.BMP"), 40, 30);
        std::fs::write(root.join("originals/IMG_0002.MOV"), b"not really a movie").unwrap();
        for (original, name) in [(photo, "IMG_0001.BMP"), (video, "IMG_0002.MOV")] {
            library
                .catalog()
                .set_original_path(original.resource_id, &format!("originals/{name}"))
                .unwrap();
        }
        let id = library
            .catalog_mut()
            .create_carousel("Test / trip", &[photo.asset_id, video.asset_id])
            .unwrap();
        let warm = Recipe {
            warmth: 0.5,
            ..Recipe::default()
        };
        library
            .catalog_mut()
            .save_carousel(
                id,
                "Test / trip",
                &[(photo.asset_id, warm), (video.asset_id, Recipe::default())],
            )
            .unwrap();
        let folder = root.join("exports/Test - trip");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("03.jpg"), b"stale").unwrap();

        let state = AppState {
            root: root.clone(),
            library: Mutex::new(library),
            gazetteer: OnceLock::new(),
        };
        let events = Mutex::new(Vec::new());
        let result = run_export(&state, &helper, id, |event| {
            if let ExportEvent::Rendering { done, .. } = event {
                events.lock().unwrap().push(done);
            }
        })
        .unwrap();

        assert_eq!(result.files, 2, "{:?}", result.problems);
        assert!(result.problems.is_empty());
        assert_eq!(PathBuf::from(&result.folder), folder);
        assert!(folder.join("01.jpg").is_file());
        assert_eq!(
            std::fs::read(folder.join("02.mov")).unwrap(),
            b"not really a movie"
        );
        assert!(!folder.join("03.jpg").exists(), "stale posts are cleared");
        assert_eq!(*events.lock().unwrap(), vec![0, 1, 2]);

        let inspected = std::process::Command::new(helper.path())
            .args(["inspect", "--in"])
            .arg(folder.join("01.jpg"))
            .output()
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&inspected.stdout).unwrap();
        assert_eq!(
            (json["width"].as_u64(), json["height"].as_u64()),
            (Some(1080), Some(1350))
        );
        assert_eq!(json["has_gps"], false);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clearing_an_export_only_removes_numbered_posts() {
        let dir = std::env::temp_dir().join(format!("rastro-export-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["01.jpg", "02.mov", "notes.txt", "123.jpg", "ab.jpg"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        clear_previous_export(&dir).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, vec!["123.jpg", "ab.jpg", "notes.txt"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

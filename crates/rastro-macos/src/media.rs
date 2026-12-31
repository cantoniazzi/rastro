//! Copying originals off the phone and rendering posts from them.

use std::path::{Path, PathBuf};

use rastro_core::edit::RenderPlan;

use crate::helper::{Error, Helper};
use crate::protocol::Record;

/// One file to copy off the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRequest {
    /// The phone's identifier for the file (the resource's `source_item_id`).
    pub id: String,
    /// File name to save it as inside the destination folder.
    pub save_as: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DownloadEvent {
    /// A human-readable status, such as asking the user to unlock the phone.
    Status {
        stage: String,
        message: String,
    },
    Downloaded {
        id: String,
        path: PathBuf,
    },
    /// The phone no longer has this file.
    Missing {
        id: String,
    },
    Failed {
        id: String,
        message: String,
    },
}

/// Copies originals into `dest`. Files already there with the right size are kept. Nothing on
/// the phone changes.
pub fn download_originals(
    helper: &Helper,
    requests: &[DownloadRequest],
    dest: &Path,
    mut on_event: impl FnMut(DownloadEvent),
) -> Result<(), Error> {
    if requests.is_empty() {
        return Ok(());
    }
    let ids_file = std::env::temp_dir().join(format!(
        "rastro-download-{}-{}.txt",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    let lines: String = requests
        .iter()
        .map(|request| format!("{}\t{}\n", request.id, safe_file_name(&request.save_as)))
        .collect();
    std::fs::write(&ids_file, lines)?;
    let result = run_download(helper, &ids_file, dest, &mut on_event);
    let _ = std::fs::remove_file(&ids_file);
    result
}

fn run_download(
    helper: &Helper,
    ids_file: &Path,
    dest: &Path,
    on_event: &mut impl FnMut(DownloadEvent),
) -> Result<(), Error> {
    let mut stream = helper.download(ids_file, dest)?;
    for record in &mut stream {
        match record? {
            Record::Status { stage, message } => on_event(DownloadEvent::Status { stage, message }),
            Record::Downloaded { id, path, .. } => on_event(DownloadEvent::Downloaded {
                id,
                path: PathBuf::from(path),
            }),
            Record::Missing { id } => on_event(DownloadEvent::Missing { id }),
            Record::DownloadError { id, message } => {
                on_event(DownloadEvent::Failed { id, message });
            }
            Record::Error { code, message } => return Err(Error::Reported { code, message }),
            _ => {}
        }
    }
    stream.finish()
}

/// Keeps a file name inside its folder and inside one line of the helper's input.
fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim_start_matches('.');
    if trimmed.is_empty() {
        "original".into()
    } else {
        trimmed.to_string()
    }
}

/// Renders one post from a local original with the platform's image engine (Core Image).
pub fn render(
    helper: &Helper,
    input: &Path,
    output: &Path,
    plan: &RenderPlan,
) -> Result<(), Error> {
    let mut stream = helper.render(input, output, plan)?;
    let mut rendered = false;
    for record in &mut stream {
        match record? {
            Record::Rendered { .. } => rendered = true,
            Record::Error { code, message } => return Err(Error::Reported { code, message }),
            _ => {}
        }
    }
    stream.finish()?;
    if rendered {
        Ok(())
    } else {
        Err(Error::Reported {
            code: "render_failed".into(),
            message: "The image engine finished without writing the post.".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_stay_in_their_folder() {
        assert_eq!(safe_file_name("12-IMG_0001.HEIC"), "12-IMG_0001.HEIC");
        assert_eq!(safe_file_name("../../etc/passwd"), "-..-etc-passwd");
        assert_eq!(safe_file_name("a\tb\nc"), "a-b-c");
        assert_eq!(safe_file_name("..."), "original");
    }
}

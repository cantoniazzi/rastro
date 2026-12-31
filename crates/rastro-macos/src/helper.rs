//! Locating and running rastro-mac-helper.

use std::io::{BufRead, BufReader, Lines};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};

use chrono::NaiveDate;

use crate::protocol::Record;

/// Path of the helper built by `build.rs`, when building on macOS.
const BUILT_HELPER: Option<&str> = option_env!("RASTRO_MAC_HELPER_BUILT");
const HELPER_NAME: &str = "rastro-mac-helper";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "rastro-mac-helper not found: build it with platform/macos/rastro-mac-helper/build.sh \
         or point RASTRO_MAC_HELPER at it"
    )]
    HelperNotFound,
    #[error("couldn't run rastro-mac-helper: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("couldn't read from rastro-mac-helper: {0}")]
    Io(#[from] std::io::Error),
    #[error("rastro-mac-helper sent an unreadable record: {0}")]
    Protocol(#[from] serde_json::Error),
    #[error("rastro-mac-helper exited with {0}")]
    Exit(ExitStatus),
    /// An error the helper reported, with a message meant for the user.
    #[error("{message}")]
    Reported { code: String, message: String },
}

pub struct Helper {
    path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// First capture date to include.
    pub from: Option<NaiveDate>,
    /// Capture dates before this one are included (exclusive).
    pub to: Option<NaiveDate>,
    /// Where to write thumbnails. `None` skips them.
    pub thumbnails_dir: Option<PathBuf>,
    pub thumbnail_size: u32,
    /// Also read GPS and EXIF metadata.
    pub metadata: bool,
    /// Sample this many items spread across the range instead of everything.
    pub limit: Option<u32>,
    /// Requests in flight against the device.
    pub concurrency: u32,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            from: None,
            to: None,
            thumbnails_dir: None,
            thumbnail_size: 512,
            metadata: true,
            limit: None,
            concurrency: 8,
        }
    }
}

impl Helper {
    /// Finds the helper: `$RASTRO_MAC_HELPER`, then next to the running executable (an app
    /// bundle), then the copy `build.rs` compiled.
    pub fn locate() -> Result<Self, Error> {
        let from_env = std::env::var_os("RASTRO_MAC_HELPER").map(PathBuf::from);
        let next_to_exe = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join(HELPER_NAME)));
        let built = BUILT_HELPER.map(PathBuf::from);
        [from_env, next_to_exe, built]
            .into_iter()
            .flatten()
            .find(|path| path.is_file())
            .map(|path| Self { path })
            .ok_or(Error::HelperNotFound)
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Starts `iphone-scan` and streams its records.
    pub fn scan(&self, options: &ScanOptions) -> Result<RecordStream, Error> {
        let mut command = Command::new(&self.path);
        command.arg("iphone-scan");
        if let Some(from) = options.from {
            command.arg("--from").arg(from.to_string());
        }
        if let Some(to) = options.to {
            command.arg("--to").arg(to.to_string());
        }
        if let Some(dir) = &options.thumbnails_dir {
            command
                .arg("--thumbs")
                .arg(dir)
                .arg("--thumb-size")
                .arg(options.thumbnail_size.to_string());
        }
        if options.metadata {
            command.arg("--metadata");
        }
        if let Some(limit) = options.limit {
            command.arg("--limit").arg(limit.to_string());
        }
        command
            .arg("--concurrency")
            .arg(options.concurrency.max(1).to_string());
        RecordStream::spawn(command)
    }
}

impl Helper {
    /// Starts `iphone-download` for the `<id>\t<file name>` lines in `ids_file`.
    pub fn download(&self, ids_file: &Path, dest: &Path) -> Result<RecordStream, Error> {
        let mut command = Command::new(&self.path);
        command
            .arg("iphone-download")
            .arg("--ids")
            .arg(ids_file)
            .arg("--dest")
            .arg(dest);
        RecordStream::spawn(command)
    }

    /// Starts `render` for one post.
    pub fn render(
        &self,
        input: &Path,
        output: &Path,
        request: &rastro_core::edit::RenderPlan,
    ) -> Result<RecordStream, Error> {
        let join = |values: &[f64]| {
            values
                .iter()
                .map(f64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut command = Command::new(&self.path);
        command
            .arg("render")
            .arg("--in")
            .arg(input)
            .arg("--out")
            .arg(output)
            .arg("--size")
            .arg(format!("{}x{}", request.width, request.height))
            .arg("--quality")
            .arg(request.quality.to_string());
        if let Some(crop) = request.crop {
            command.arg("--crop").arg(join(&crop));
        }
        if let Some(matrix) = request.matrix {
            command.arg("--matrix").arg(join(&matrix));
        }
        RecordStream::spawn(command)
    }
}

/// Records from a running helper. Iterate it, then call [`RecordStream::finish`].
pub struct RecordStream {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

impl RecordStream {
    fn spawn(mut command: Command) -> Result<Self, Error> {
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(Error::Spawn)?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::Spawn(std::io::Error::other("no stdout pipe")))?;
        Ok(Self {
            child,
            lines: BufReader::new(stdout).lines(),
        })
    }

    /// Waits for the helper to exit. A non-zero exit after an `error` record is expected;
    /// callers should report that record rather than this error.
    pub fn finish(mut self) -> Result<(), Error> {
        let status = self.child.wait()?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::Exit(status))
        }
    }
}

impl Iterator for RecordStream {
    type Item = Result<Record, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let line = match self.lines.next()? {
                Ok(line) => line,
                Err(error) => return Some(Err(error.into())),
            };
            if line.trim().is_empty() {
                continue;
            }
            return Some(serde_json::from_str(&line).map_err(Error::from));
        }
    }
}

impl Drop for RecordStream {
    fn drop(&mut self) {
        // Don't leave the helper holding the device session if the caller bailed out early.
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

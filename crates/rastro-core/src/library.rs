//! A library: a folder on disk holding the catalog and everything derived from the media.
//!
//! ```text
//! <root>/
//!   catalog.sqlite   the catalog
//!   thumbnails/      grid thumbnails
//!   originals/       originals copied in from sources that can go away (phones)
//!   exports/         rendered posts
//! ```
//!
//! Paths stored in the catalog are relative to the root, so a library can be moved or backed
//! up as a single folder.

use std::path::{Path, PathBuf};

use crate::catalog::Catalog;
use crate::error::{Error, Result};

pub struct Library {
    root: PathBuf,
    catalog: Catalog,
}

impl Library {
    pub const CATALOG_FILE: &'static str = "catalog.sqlite";
    pub const THUMBNAILS_DIR: &'static str = "thumbnails";
    pub const ORIGINALS_DIR: &'static str = "originals";
    pub const EXPORTS_DIR: &'static str = "exports";

    /// Opens the library at `root`, creating its folders and catalog if needed.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        for dir in [
            root.clone(),
            root.join(Self::THUMBNAILS_DIR),
            root.join(Self::ORIGINALS_DIR),
            root.join(Self::EXPORTS_DIR),
        ] {
            std::fs::create_dir_all(&dir).map_err(|source| Error::Io { path: dir, source })?;
        }
        let catalog = Catalog::open(&root.join(Self::CATALOG_FILE))?;
        Ok(Self { root, catalog })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn thumbnails_dir(&self) -> PathBuf {
        self.root.join(Self::THUMBNAILS_DIR)
    }

    pub fn originals_dir(&self) -> PathBuf {
        self.root.join(Self::ORIGINALS_DIR)
    }

    pub fn exports_dir(&self) -> PathBuf {
        self.root.join(Self::EXPORTS_DIR)
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn catalog_mut(&mut self) -> &mut Catalog {
        &mut self.catalog
    }

    /// Expresses a path inside the library relative to its root, with `/` separators, for
    /// storing in the catalog. Returns `None` for paths outside the library.
    pub fn relative_path(&self, path: &Path) -> Option<String> {
        let relative = path.strip_prefix(&self.root).ok()?;
        let parts: Option<Vec<&str>> = relative.iter().map(|part| part.to_str()).collect();
        Some(parts?.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_creates_layout_and_relativizes_paths() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().join("RASTRO")).unwrap();
        assert!(library.thumbnails_dir().is_dir());
        assert!(library.root().join(Library::CATALOG_FILE).is_file());
        let thumb = library.thumbnails_dir().join("abc.jpg");
        assert_eq!(
            library.relative_path(&thumb).as_deref(),
            Some("thumbnails/abc.jpg")
        );
        assert_eq!(library.relative_path(Path::new("/elsewhere/x.jpg")), None);
    }
}

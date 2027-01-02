// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use std::path::PathBuf;

use tauri::{AppHandle, Runtime};

use crate::{FilePath, OpenOptions};

/// Access to the file system APIs on desktop.
///
/// Retrieved with [`crate::FsExt::fs`].
pub struct Fs<R: Runtime>(pub(crate) AppHandle<R>);

fn path_or_err<P: Into<FilePath>>(p: P) -> std::io::Result<PathBuf> {
    match p.into() {
        FilePath::Path(p) => Ok(p),
        FilePath::Url(u) if u.scheme() == "file" => u
            .to_file_path()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid file URL")),
        FilePath::Url(_) => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "cannot use a URL to load files on desktop and iOS",
        )),
    }
}

impl<R: Runtime> Fs<R> {
    /// Creates bookmark data for a path or URL by encoding it.
    ///
    /// The `read` and `write` arguments are ignored on desktop.
    pub fn take_persistable_bookmark<P: Into<FilePath>>(
        &self,
        path: P,
        _read: bool,
        _write: bool,
    ) -> std::io::Result<crate::BookmarkData> {
        Ok(crate::encode_bookmark_path(&path.into()))
    }

    /// Resolves bookmark data to its file path or URL.
    pub fn get_path_from_bookmark(
        &self,
        bookmark: crate::BookmarkData,
    ) -> std::io::Result<crate::ReturnedBookmark> {
        Ok(crate::ReturnedBookmark {
            path: crate::decode_bookmark_path(&bookmark)?,
            should_refresh: false,
        })
    }

    /// Releases persistable read and/or write permission for a URI.
    ///
    /// This is a no-op on desktop.
    pub fn release_persistable_bookmark<P: Into<FilePath>>(
        &self,
        _path: P,
        _read: bool,
        _write: bool,
    ) -> std::io::Result<()> {
        Ok(())
    }

    /// Open a file.
    ///
    /// # Platform-specific
    ///
    /// - **iOS**: This method will automatically start accessing a security-scoped resource if the path is a file URL.
    ///   You must call `stop_accessing_security_scoped_resource` when you're done accessing the file.
    pub fn open<P: Into<FilePath>>(
        &self,
        path: P,
        opts: OpenOptions,
    ) -> std::io::Result<std::fs::File> {
        let path = path_or_err(path)?;
        std::fs::OpenOptions::from(opts).open(path)
    }
}

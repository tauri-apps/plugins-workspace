// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use serde::de::DeserializeOwned;
use tauri::{AppHandle, Runtime, plugin::PluginApi};

use crate::{FilePath, OpenOptions};

/// Access to the file system APIs on iOS.
///
/// Opening a `file://` URL automatically starts accessing the matching security-scoped resource.
///
/// Retrieved with [`crate::FsExt::fs`].
pub struct Fs<R: Runtime> {
    _phantom: std::marker::PhantomData<fn() -> R>,
}

pub fn init<R: Runtime, C: DeserializeOwned>(
    _app: &AppHandle<R>,
    _api: PluginApi<R, C>,
) -> crate::Result<Fs<R>> {
    Ok(Fs {
        _phantom: std::marker::PhantomData,
    })
}

impl<R: Runtime> Fs<R> {
    /// Creates an iOS security-scoped bookmark for a file path or `file://` URL.
    ///
    /// The `read` and `write` arguments are ignored on iOS.
    ///
    /// # Errors
    ///
    /// Returns an error if the path is not a file path or file URL, or the bookmark cannot be
    /// created.
    pub fn take_persistable_bookmark<P: Into<FilePath>>(
        &self,
        path: P,
        _read: bool,
        _write: bool,
    ) -> std::io::Result<crate::BookmarkData> {
        use std::ptr::NonNull;

        use objc2_foundation::{NSString, NSURL, NSURLBookmarkCreationOptions};

        let url = match path.into() {
            FilePath::Url(url) if url.scheme() == "file" => url,
            FilePath::Url(_) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "persistable bookmarks require a file URL",
                ));
            }
            FilePath::Path(path) => url::Url::from_file_path(path).map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "failed to convert path to a file URL",
                )
            })?,
        };
        let url_string = NSString::from_str(url.as_str());
        let ns_url = NSURL::URLWithString(&url_string).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "failed to create NSURL from file URL",
            )
        })?;
        let data = ns_url
            .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                NSURLBookmarkCreationOptions::empty(),
                None,
                None,
            )
            .map_err(|error| {
                std::io::Error::other(format!("failed to create bookmark data: {error:?}"))
            })?;

        let len = data.length();
        let mut bookmark = vec![0; len];
        if len > 0 {
            let buffer = NonNull::new(bookmark.as_mut_ptr().cast())
                .expect("a non-empty vector has a non-null buffer");
            unsafe { data.getBytes_length(buffer, len) };
        }
        Ok(bookmark)
    }

    /// Resolves iOS security-scoped bookmark data to its file URL.
    ///
    /// # Errors
    ///
    /// Returns an error if the bookmark data cannot be resolved.
    pub fn get_path_from_bookmark(
        &self,
        bookmark: crate::BookmarkData,
    ) -> std::io::Result<crate::ReturnedBookmark> {
        use objc2::runtime::Bool;
        use objc2_foundation::{NSData, NSURL, NSURLBookmarkResolutionOptions};

        let bytes = if bookmark.is_empty() {
            std::ptr::null()
        } else {
            bookmark.as_ptr().cast()
        };
        let bookmark_data = unsafe { NSData::dataWithBytes_length(bytes, bookmark.len()) };
        let mut should_refresh = Bool::NO;
        let url = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                &bookmark_data,
                NSURLBookmarkResolutionOptions::empty(),
                None,
                &mut should_refresh,
            )
        }
        .map_err(|error| {
            std::io::Error::other(format!("failed to resolve bookmark data: {error:?}"))
        })?;
        let absolute_string = url.absoluteString().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "resolved bookmark URL has no absolute string",
            )
        })?;
        let url = url::Url::parse(&absolute_string.to_string())
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        Ok(crate::ReturnedBookmark {
            path: FilePath::Url(url),
            should_refresh: should_refresh.as_bool(),
        })
    }

    /// Releases persistable read and/or write permission for a URI.
    ///
    /// This is a no-op on iOS.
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
    ///   You must call [`Self::stop_accessing_security_scoped_resource`] when you're done accessing the file.
    pub fn open<P: Into<FilePath>>(
        &self,
        path: P,
        opts: OpenOptions,
    ) -> std::io::Result<std::fs::File> {
        use objc2_foundation::{NSString, NSURL};

        match path.into() {
            FilePath::Url(url) if url.scheme() == "file" => {
                // Handle security-scoped URLs on iOS
                let url_string = url.as_str();
                let url_nsstring = NSString::from_str(url_string);

                // Create NSURL from the URL string
                // URLWithString may return None for invalid URLs, but file:// URLs should be valid
                let ns_url = NSURL::URLWithString(&url_nsstring);
                if let Some(ns_url) = ns_url {
                    // Start accessing the security-scoped resource
                    // This is required for files outside the app's sandbox (e.g., from file picker)
                    // Note: We don't call stopAccessingSecurityScopedResource here because
                    // the file handle needs to remain accessible while the File is in use.
                    // The access will be automatically stopped when the app is backgrounded or terminated.
                    unsafe {
                        let success = ns_url.startAccessingSecurityScopedResource();
                        if success {
                            log::debug!(
                                "Started accessing security-scoped resource for URL: {}",
                                url_string
                            );
                        } else {
                            log::warn!(
                                "Failed to start accessing security-scoped resource for URL: {}",
                                url_string
                            );
                        }
                    }
                } else {
                    log::debug!(
                        "Failed to create NSURL from URL: {}, ignoring security-scoped resource access request",
                        url_string
                    );
                }

                // Convert URL to path and open the file
                let path = url.to_file_path().map_err(|_| {
                    std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid file URL")
                })?;
                std::fs::OpenOptions::from(opts).open(path)
            }
            FilePath::Url(_) => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "cannot use a non-file URL to load files on iOS",
            )),
            FilePath::Path(p) => {
                // Regular path, no security-scoped resource handling needed
                std::fs::OpenOptions::from(opts).open(p)
            }
        }
    }

    /// Stops accessing a security-scoped resource for the given file path or URL.
    /// This should be called when you're done accessing a file that was opened
    /// using a security-scoped URL (e.g., from a file picker).
    ///
    /// # Arguments
    ///
    /// * `path` - A file path or URL that was previously accessed via `startAccessingSecurityScopedResource`
    ///
    /// # Returns
    ///
    /// Returns `Ok(())` if successful, or an error if the path/URL is invalid or not a file URL.
    pub fn stop_accessing_security_scoped_resource<P: Into<FilePath>>(
        &self,
        path: P,
    ) -> crate::Result<()> {
        use objc2_foundation::{NSString, NSURL};

        let file_path = path.into();
        let url_string = match file_path {
            FilePath::Url(url) => {
                if url.scheme() != "file" {
                    return Err(crate::Error::InvalidPathUrl);
                }
                url.as_str().to_string()
            }
            FilePath::Path(p) => {
                // Convert path to file URL
                url::Url::from_file_path(&p)
                    .map_err(|_| crate::Error::InvalidPathUrl)?
                    .as_str()
                    .to_string()
            }
        };

        let url_nsstring = NSString::from_str(&url_string);
        let ns_url = NSURL::URLWithString(&url_nsstring);
        if let Some(ns_url) = ns_url {
            // Stop accessing the security-scoped resource
            unsafe {
                ns_url.stopAccessingSecurityScopedResource();
            }
        } else {
            return Err(crate::Error::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "failed to create NSURL from URL",
            )));
        }

        Ok(())
    }
}

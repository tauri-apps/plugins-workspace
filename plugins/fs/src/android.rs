// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use serde::Serialize;
use serde::de::DeserializeOwned;
use tauri::{AppHandle, Runtime, plugin::PluginApi};

use crate::{FilePath, OpenOptions, models::*};

const PLUGIN_IDENTIFIER: &str = "com.plugin.fs";

/// Access to the file system APIs on Android.
///
/// In addition to regular file system paths, it can read `content://` URIs
/// and Android asset paths by resolving them with the Android plugin implementation.
///
/// Retrieved with [`crate::FsExt::fs`].
pub struct Fs<R: Runtime>(tauri::plugin::PluginHandle<R>);

pub fn init<R: Runtime, C: DeserializeOwned>(
    _app: &AppHandle<R>,
    api: PluginApi<R, C>,
) -> crate::Result<Fs<R>> {
    let handle = api
        .register_android_plugin(PLUGIN_IDENTIFIER, "FsPlugin")
        .unwrap();
    Ok(Fs(handle))
}

impl<R: Runtime> Fs<R> {
    /// Creates bookmark data for a path and retains Android URI permissions when needed.
    ///
    /// # Errors
    ///
    /// Returns an `InvalidInput` error if `uri` is not a `content://` URI. The Android system
    /// may also reject the request if the URI was not granted with persistable permissions.
    pub fn take_persistable_bookmark<P: Into<FilePath>>(
        &self,
        path: P,
        read: bool,
        write: bool,
    ) -> std::io::Result<crate::BookmarkData> {
        let path = path.into();
        let uri = match &path {
            FilePath::Url(uri) if uri.scheme() == "content" => uri,
            _ => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "persistable URI permissions require a content:// URI",
                ));
            }
        };

        self.0
            .run_mobile_plugin::<()>(
                "takePersistableUriPermission",
                PersistableUriPermissionPayload {
                    uri: uri.as_str(),
                    read,
                    write,
                },
            )
            .map_err(|error| {
                std::io::Error::other(format!(
                    "failed to take persistable URI permission: {error}"
                ))
            })?;
        Ok(crate::encode_bookmark_path(&path))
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

    /// Releases persistable read and/or write permission for a `content://` URI.
    ///
    /// # Errors
    ///
    /// Returns an `InvalidInput` error if `uri` is not a `content://` URI. The Android system
    /// may also reject the request if the URI permission is not currently held.
    pub fn release_persistable_bookmark<P: Into<FilePath>>(
        &self,
        path: P,
        read: bool,
        write: bool,
    ) -> std::io::Result<()> {
        let uri = match path.into() {
            FilePath::Url(uri) if uri.scheme() == "content" => uri,
            _ => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "persistable URI permissions require a content:// URI",
                ));
            }
        };

        self.0
            .run_mobile_plugin(
                "releasePersistableUriPermission",
                PersistableUriPermissionPayload {
                    uri: uri.as_str(),
                    read,
                    write,
                },
            )
            .map_err(|error| {
                std::io::Error::other(format!(
                    "failed to release persistable URI permission: {error}"
                ))
            })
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
        match path.into() {
            FilePath::Url(u) => self
                .resolve_content_uri(u.to_string(), opts.android_mode())
                .map_err(|e| std::io::Error::other(format!("failed to open file: {e}"))),
            FilePath::Path(p) => {
                // tauri::utils::platform::resources_dir() returns a PathBuf with the Android asset URI prefix
                // we must resolve that file with the Android API
                if p.strip_prefix(tauri::utils::platform::ANDROID_ASSET_PROTOCOL_URI_PREFIX)
                    .is_ok()
                {
                    self.resolve_content_uri(p.to_string_lossy(), opts.android_mode())
                        .map_err(|e| std::io::Error::other(format!("failed to open file: {e}")))
                } else {
                    std::fs::OpenOptions::from(opts).open(p)
                }
            }
        }
    }

    fn resolve_content_uri(
        &self,
        uri: impl Into<String>,
        mode: impl Into<String>,
    ) -> crate::Result<std::fs::File> {
        let uri = uri.into();
        let result = self.0.run_mobile_plugin::<GetFileDescriptorResponse>(
            "getFileDescriptor",
            GetFileDescriptorPayload {
                uri: uri.clone(),
                mode: mode.into(),
            },
        )?;
        if let Some(fd) = result.fd {
            Ok(unsafe {
                use std::os::fd::FromRawFd;
                std::fs::File::from_raw_fd(fd)
            })
        } else {
            // the content provider did not return a file descriptor, e.g. for virtual files
            Err(crate::Error::Io(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                format!("no file descriptor available for {uri}"),
            )))
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PersistableUriPermissionPayload<'a> {
    uri: &'a str,
    read: bool,
    write: bool,
}

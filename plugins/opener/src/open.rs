// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

//! Types and functions related to shell.

use std::{ffi::OsStr, path::Path};

pub(crate) fn open<P: AsRef<OsStr>, S: AsRef<str>>(path: P, with: Option<S>) -> crate::Result<()> {
    match with {
        Some(program) => ::open::with_detached(path, program.as_ref()),
        None => ::open::that_detached(path),
    }
    .map_err(Into::into)
}

#[cfg(target_os = "macos")]
fn parse_macos_url(url: &str) -> Option<impl std::ops::Deref<Target = objc2_foundation::NSURL>> {
    use objc2_foundation::{NSString, NSURL};

    let ns_str = NSString::from_str(url);
    // these Foundation calls are only `unsafe` before objc2-foundation 0.3.2
    #[allow(unused_unsafe)]
    let ns_url = unsafe { NSURL::URLWithString(&ns_str) }?;
    #[allow(unused_unsafe)]
    unsafe { ns_url.scheme() }?;
    Some(ns_url)
}

#[cfg(target_os = "macos")]
fn open_url_macos(url: &str) -> crate::Result<()> {
    use objc2_app_kit::NSWorkspace;

    let Some(ns_url) = parse_macos_url(url) else {
        // Fall back to `/usr/bin/open` for inputs `NSURL` cannot parse (e.g. unescaped
        // characters on older macOS releases or schemeless strings).
        return open(url, None::<&str>);
    };

    // these AppKit calls are only `unsafe` before objc2-app-kit 0.3.2
    #[allow(unused_unsafe)]
    let opened = unsafe { NSWorkspace::sharedWorkspace().openURL(&ns_url) };
    if opened {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("failed to open URL: {url}")).into())
    }
}

/// Opens URL with the program specified in `with`, or system default if `None`.
///
/// ## Platform-specific:
///
/// - **Android / iOS**: Always opens using default program.
///
/// # Examples
///
/// ```rust,no_run
/// tauri::Builder::default()
///   .setup(|app| {
///     // open the given URL on the system default browser
///     tauri_plugin_opener::open_url("https://github.com/tauri-apps/tauri", None::<&str>)?;
///     Ok(())
///   });
/// ```
pub fn open_url<P: AsRef<str>, S: AsRef<str>>(url: P, with: Option<S>) -> crate::Result<()> {
    let url = url.as_ref();
    #[cfg(target_os = "macos")]
    if with.is_none() {
        return open_url_macos(url);
    }
    open(url, with)
}

/// Opens path with the program specified in `with`, or system default if `None`.
///
/// ## Platform-specific:
///
/// - **Android / iOS**: Always opens using default program.
///
/// # Examples
///
/// ```rust,no_run
/// tauri::Builder::default()
///   .setup(|app| {
///     // open the given URL on the system default explorer
///     tauri_plugin_opener::open_path("/path/to/file", None::<&str>)?;
///     Ok(())
///   });
/// ```
pub fn open_path<P: AsRef<Path>, S: AsRef<str>>(path: P, with: Option<S>) -> crate::Result<()> {
    let path = path.as_ref();
    if with.is_none() {
        // Returns an IO error if not exists, and besides `exists()` is a shorthand for `metadata()`
        _ = path.metadata()?;
    }
    open(path, with)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::parse_macos_url;

    #[test]
    fn parses_standard_urls_with_scheme() {
        assert!(parse_macos_url("https://tauri.app/v2/?a=1#section").is_some());
        assert!(parse_macos_url("http://localhost:1420/path").is_some());
        assert!(parse_macos_url("mailto:user@example.com").is_some());
        assert!(parse_macos_url("tel:+15551234567").is_some());
        assert!(parse_macos_url("custom-scheme://open/item").is_some());
    }

    #[test]
    fn rejects_schemeless_strings_for_nsurl_path() {
        assert!(parse_macos_url("/tmp/some/file.txt").is_none());
        assert!(parse_macos_url("example.com/no-scheme").is_none());
        assert!(parse_macos_url("").is_none());
    }
}

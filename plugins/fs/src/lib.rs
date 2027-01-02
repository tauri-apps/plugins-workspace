// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

//! Access the file system.
//!
//! ## Cargo features
//!
//! - **watch**: Enables the `watch` command backed by [`notify`](http://crates.io/crates/notify).

// TODO(v3): consider redesign the API to implement automatic stopAccessingSecurityScopedResource on iOS
// this likely requires returning a handle to a resource so we can impl Drop for it

#![doc(
    html_logo_url = "https://github.com/tauri-apps/tauri/raw/dev/app-icon.png",
    html_favicon_url = "https://github.com/tauri-apps/tauri/raw/dev/app-icon.png"
)]

use std::io::Read;
#[cfg(target_os = "ios")]
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, DragDropEvent, Manager, RunEvent, Runtime, WindowEvent,
    ipc::ScopeObject,
    plugin::{Builder as PluginBuilder, TauriPlugin},
    utils::{acl::Value, config::FsScope},
};

#[cfg(target_os = "android")]
mod android;
mod commands;
mod config;
#[cfg(desktop)]
mod desktop;
mod error;
mod file_path;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "android")]
mod models;
mod scope;
#[cfg(feature = "watch")]
mod watcher;

#[cfg(target_os = "android")]
pub use android::Fs;
#[cfg(desktop)]
pub use desktop::Fs;
#[cfg(target_os = "ios")]
pub use ios::Fs;

pub use error::Error;

pub use file_path::FilePath;
pub use file_path::SafeFilePath;

/// Opaque platform-specific data returned by the `take_persistable_bookmark` command.
pub type BookmarkData = Vec<u8>;

/// The path resolved from bookmark data and whether the bookmark needs refreshing.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnedBookmark {
    /// The resolved file path or URL.
    pub path: FilePath,
    /// Whether the bookmark data is stale and should be replaced.
    pub should_refresh: bool,
}

#[cfg(not(target_os = "ios"))]
pub(crate) fn encode_bookmark_path(path: &FilePath) -> BookmarkData {
    path.to_string().into_bytes()
}

#[cfg(not(target_os = "ios"))]
pub(crate) fn decode_bookmark_path(bookmark: &BookmarkData) -> std::io::Result<FilePath> {
    let path = std::str::from_utf8(bookmark)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let path = path
        .parse::<SafeFilePath>()
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()))?;
    Ok(path.into())
}

type Result<T> = std::result::Result<T, Error>;

/// Options and flags which can be used to configure how a file is opened.
///
/// This builder exposes the ability to configure how a [`std::fs::File`] is opened and
/// what operations are permitted on the open file. Build it with [`OpenOptions::new`],
/// chain calls to the setter methods and pass it to [`Fs::open`].
///
/// The `read` option defaults to `true`, every other option defaults to `false`.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenOptions {
    #[serde(default = "default_true")]
    read: bool,
    #[serde(default)]
    write: bool,
    #[serde(default)]
    append: bool,
    #[serde(default)]
    truncate: bool,
    #[serde(default)]
    create: bool,
    #[serde(default)]
    create_new: bool,
    #[serde(default)]
    #[allow(unused)]
    mode: Option<u32>,
    // Never deserialized: the webview must not be able to pass arbitrary `open(2)` flags
    // (e.g. `O_TRUNC`), it can only be set from Rust with `OpenOptionsExt::custom_flags`.
    #[serde(skip)]
    #[allow(unused)]
    custom_flags: Option<i32>,
}

fn default_true() -> bool {
    true
}

impl From<OpenOptions> for std::fs::OpenOptions {
    fn from(open_options: OpenOptions) -> Self {
        let mut opts = std::fs::OpenOptions::new();

        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            if let Some(mode) = open_options.mode {
                opts.mode(mode);
            }
            if let Some(flags) = open_options.custom_flags {
                opts.custom_flags(flags);
            }
        }

        opts.read(open_options.read)
            .write(open_options.write)
            .create(open_options.create)
            .append(open_options.append)
            .truncate(open_options.truncate)
            .create_new(open_options.create_new);

        opts
    }
}

impl OpenOptions {
    /// Creates a blank new set of options ready for configuration.
    ///
    /// All options are initially set to `false`.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use std::path::Path;
    /// use tauri_plugin_fs::{FsExt, OpenOptions};
    ///
    /// tauri::Builder::default()
    ///   .setup(|app| {
    ///     let mut options = OpenOptions::new();
    ///     options.read(true);
    ///     let file = app.fs().open(Path::new("foo.txt"), options)?;
    ///     Ok(())
    ///   });
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the option for read access.
    ///
    /// This option, when true, will indicate that the file should be
    /// `read`-able if opened.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use std::path::Path;
    /// use tauri_plugin_fs::{FsExt, OpenOptions};
    ///
    /// tauri::Builder::default()
    ///   .setup(|app| {
    ///     let mut options = OpenOptions::new();
    ///     options.read(true);
    ///     let file = app.fs().open(Path::new("foo.txt"), options)?;
    ///     Ok(())
    ///   });
    /// ```
    pub fn read(&mut self, read: bool) -> &mut Self {
        self.read = read;
        self
    }

    /// Sets the option for write access.
    ///
    /// This option, when true, will indicate that the file should be
    /// `write`-able if opened.
    ///
    /// If the file already exists, any write calls on it will overwrite its
    /// contents, without truncating it.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use std::path::Path;
    /// use tauri_plugin_fs::{FsExt, OpenOptions};
    ///
    /// tauri::Builder::default()
    ///   .setup(|app| {
    ///     let mut options = OpenOptions::new();
    ///     options.write(true);
    ///     let file = app.fs().open(Path::new("foo.txt"), options)?;
    ///     Ok(())
    ///   });
    /// ```
    pub fn write(&mut self, write: bool) -> &mut Self {
        self.write = write;
        self
    }

    /// Sets the option for the append mode.
    ///
    /// This option, when true, means that writes will append to a file instead
    /// of overwriting previous contents.
    /// Note that setting `.write(true).append(true)` has the same effect as
    /// setting only `.append(true)`.
    ///
    /// Append mode guarantees that writes will be positioned at the current end of file,
    /// even when there are other processes or threads appending to the same file. This is
    /// unlike <code>[seek]\([SeekFrom]::[End]\(0))</code> followed by `write()`, which
    /// has a race between seeking and writing during which another writer can write, with
    /// our `write()` overwriting their data.
    ///
    /// Keep in mind that this does not necessarily guarantee that data appended by
    /// different processes or threads does not interleave. The amount of data accepted a
    /// single `write()` call depends on the operating system and file system. A
    /// successful `write()` is allowed to write only part of the given data, so even if
    /// you're careful to provide the whole message in a single call to `write()`, there
    /// is no guarantee that it will be written out in full. If you rely on the filesystem
    /// accepting the message in a single write, make sure that all data that belongs
    /// together is written in one operation. This can be done by concatenating strings
    /// before passing them to [`write()`].
    ///
    /// If a file is opened with both read and append access, beware that after
    /// opening, and after every write, the position for reading may be set at the
    /// end of the file. So, before writing, save the current position (using
    /// <code>[Seek]::[stream_position]</code>), and restore it before the next read.
    ///
    /// ## Note
    ///
    /// This function doesn't create the file if it doesn't exist. Use the
    /// [`OpenOptions::create`] method to do so.
    ///
    /// [`write()`]: std::io::Write::write "io::Write::write"
    /// [`flush()`]: std::io::Write::flush "io::Write::flush"
    /// [Seek]: std::io::Seek "io::Seek"
    /// [stream_position]: std::io::Seek::stream_position "io::Seek::stream_position"
    /// [seek]: std::io::Seek::seek "io::Seek::seek"
    /// [SeekFrom]: std::io::SeekFrom "io::SeekFrom"
    /// [Current]: std::io::SeekFrom::Current "io::SeekFrom::Current"
    /// [End]: std::io::SeekFrom::End "io::SeekFrom::End"
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use std::path::Path;
    /// use tauri_plugin_fs::{FsExt, OpenOptions};
    ///
    /// tauri::Builder::default()
    ///   .setup(|app| {
    ///     let mut options = OpenOptions::new();
    ///     options.append(true);
    ///     let file = app.fs().open(Path::new("foo.txt"), options)?;
    ///     Ok(())
    ///   });
    /// ```
    pub fn append(&mut self, append: bool) -> &mut Self {
        self.append = append;
        self
    }

    /// Sets the option for truncating a previous file.
    ///
    /// If a file is successfully opened with this option set it will truncate
    /// the file to 0 length if it already exists.
    ///
    /// The file must be opened with write access for truncate to work.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use std::path::Path;
    /// use tauri_plugin_fs::{FsExt, OpenOptions};
    ///
    /// tauri::Builder::default()
    ///   .setup(|app| {
    ///     let mut options = OpenOptions::new();
    ///     options.write(true).truncate(true);
    ///     let file = app.fs().open(Path::new("foo.txt"), options)?;
    ///     Ok(())
    ///   });
    /// ```
    pub fn truncate(&mut self, truncate: bool) -> &mut Self {
        self.truncate = truncate;
        self
    }

    /// Sets the option to create a new file, or open it if it already exists.
    ///
    /// In order for the file to be created, [`OpenOptions::write`] or
    /// [`OpenOptions::append`] access must be used.
    ///
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use std::path::Path;
    /// use tauri_plugin_fs::{FsExt, OpenOptions};
    ///
    /// tauri::Builder::default()
    ///   .setup(|app| {
    ///     let mut options = OpenOptions::new();
    ///     options.write(true).create(true);
    ///     let file = app.fs().open(Path::new("foo.txt"), options)?;
    ///     Ok(())
    ///   });
    /// ```
    pub fn create(&mut self, create: bool) -> &mut Self {
        self.create = create;
        self
    }

    /// Sets the option to create a new file, failing if it already exists.
    ///
    /// No file is allowed to exist at the target location, also no (dangling) symlink. In this
    /// way, if the call succeeds, the file returned is guaranteed to be new.
    /// If a file exists at the target location, creating a new file will fail with [`AlreadyExists`]
    /// or another error based on the situation. See [`std::fs::OpenOptions::open`] for a
    /// non-exhaustive list of likely errors.
    ///
    /// This option is useful because it is atomic. Otherwise between checking
    /// whether a file exists and creating a new one, the file may have been
    /// created by another process (a TOCTOU race condition / attack).
    ///
    /// If `.create_new(true)` is set, [`.create()`] and [`.truncate()`] are
    /// ignored.
    ///
    /// The file must be opened with write or append access in order to create
    /// a new file.
    ///
    /// [`.create()`]: OpenOptions::create
    /// [`.truncate()`]: OpenOptions::truncate
    /// [`AlreadyExists`]: std::io::ErrorKind::AlreadyExists
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use std::path::Path;
    /// use tauri_plugin_fs::{FsExt, OpenOptions};
    ///
    /// tauri::Builder::default()
    ///   .setup(|app| {
    ///     let mut options = OpenOptions::new();
    ///     options.write(true).create_new(true);
    ///     let file = app.fs().open(Path::new("foo.txt"), options)?;
    ///     Ok(())
    ///   });
    /// ```
    pub fn create_new(&mut self, create_new: bool) -> &mut Self {
        self.create_new = create_new;
        self
    }
}

#[cfg(unix)]
impl std::os::unix::fs::OpenOptionsExt for OpenOptions {
    fn custom_flags(&mut self, flags: i32) -> &mut Self {
        self.custom_flags.replace(flags);
        self
    }

    fn mode(&mut self, mode: u32) -> &mut Self {
        self.mode.replace(mode);
        self
    }
}

impl OpenOptions {
    /// The mode passed to `ContentResolver.openAssetFileDescriptor` / `ParcelFileDescriptor.parseMode`,
    /// which only accept `r`, `w`, `wt`, `wa`, `rw` and `rwt`.
    ///
    /// `create` and `create_new` have no equivalent: whether a missing file is created
    /// depends on the content provider.
    #[cfg(any(target_os = "android", test))]
    fn android_mode(&self) -> &'static str {
        match (self.read, self.write || self.append) {
            (_, false) => "r",
            // there is no read + append mode, and `read` defaults to `true` from JavaScript:
            // honor the explicit append
            (_, true) if self.append => "wa",
            (true, true) if self.truncate => "rwt",
            (true, true) => "rw",
            (false, true) if self.truncate => "wt",
            (false, true) => "w",
        }
    }
}

impl<R: Runtime> Fs<R> {
    /// Reads the entire contents of a file into a string.
    ///
    /// The file is opened in read-only mode with [`Fs::open`].
    ///
    /// # Errors
    ///
    /// Returns an error if `path` cannot be opened for reading or if its
    /// contents are not valid UTF-8.
    pub fn read_to_string<P: Into<FilePath>>(&self, path: P) -> std::io::Result<String> {
        let mut s = String::new();
        self.open(
            path,
            OpenOptions {
                read: true,
                ..Default::default()
            },
        )?
        .read_to_string(&mut s)?;
        Ok(s)
    }

    /// Reads the entire contents of a file into a bytes vector.
    ///
    /// The file is opened in read-only mode with [`Fs::open`].
    ///
    /// # Errors
    ///
    /// Returns an error if `path` cannot be opened for reading.
    pub fn read<P: Into<FilePath>>(&self, path: P) -> std::io::Result<Vec<u8>> {
        let mut buf = Vec::new();
        self.open(
            path,
            OpenOptions {
                read: true,
                ..Default::default()
            },
        )?
        .read_to_end(&mut buf)?;
        Ok(buf)
    }
}

// implement ScopeObject here instead of in the scope module because it is also used on the build script
// and we don't want to add tauri as a build dependency
impl ScopeObject for scope::Entry {
    type Error = Error;
    fn deserialize<R: Runtime>(
        app: &AppHandle<R>,
        raw: Value,
    ) -> std::result::Result<Self, Self::Error> {
        let path = serde_json::from_value(raw.into()).map(|raw| match raw {
            scope::EntryRaw::Value(path) => path,
            scope::EntryRaw::Object { path } => path,
        })?;

        match app.path().parse(path) {
            Ok(path) => Ok(Self { path: Some(path) }),
            #[cfg(not(target_os = "android"))]
            Err(tauri::Error::UnknownPath) => Ok(Self { path: None }),
            Err(err) => Err(err.into()),
        }
    }
}

pub(crate) struct Scope {
    pub(crate) scope: tauri::fs::Scope,
    pub(crate) require_literal_leading_dot: Option<bool>,
    pub(crate) scope_dropped_paths: bool,
}

/// Tracks which paths have active security-scoped resource access on iOS.
#[cfg(target_os = "ios")]
pub(crate) struct SecurityScopedResources {
    /// Set of file URLs that are currently accessing security-scoped resources.
    /// The key is the URL string representation.
    pub(crate) active_urls: Mutex<std::collections::HashSet<String>>,
}

#[cfg(target_os = "ios")]
impl SecurityScopedResources {
    pub(crate) fn new() -> Self {
        Self {
            active_urls: Mutex::new(std::collections::HashSet::new()),
        }
    }

    pub(crate) fn is_tracked_manually(&self, url: &str) -> bool {
        self.active_urls.lock().unwrap().contains(url)
    }

    pub(crate) fn track_manually(&self, url: String) {
        self.active_urls.lock().unwrap().insert(url);
    }

    pub(crate) fn remove(&self, url: &str) {
        self.active_urls.lock().unwrap().remove(url);
    }
}

#[cfg(not(target_os = "ios"))]
pub(crate) struct SecurityScopedResources;

#[cfg(not(target_os = "ios"))]
impl SecurityScopedResources {
    pub(crate) fn new() -> Self {
        Self
    }

    #[allow(dead_code)] // Used on iOS, but not on other platforms
    pub(crate) fn is_tracked_manually(&self, _url: &str) -> bool {
        false
    }

    #[allow(dead_code)] // Used on iOS, but not on other platforms
    pub(crate) fn track_manually(&self, _url: String) {}

    #[allow(dead_code)] // Used on iOS, but not on other platforms
    pub(crate) fn remove(&self, _url: &str) {}
}

/// Extension trait implemented by every [`Manager`] (the app handle, windows, webviews, ...)
/// to access the file system plugin APIs.
///
/// # Examples
///
/// ```rust,no_run
/// use std::path::Path;
/// use tauri::Runtime;
/// use tauri_plugin_fs::FsExt;
///
/// fn setup<R: Runtime>(app: &tauri::App<R>) -> Result<(), Box<dyn std::error::Error>> {
///     // allow the app to access a directory that is not part of the static scope
///     app.fs_scope().allow_directory(Path::new("/path/to/directory"), true)?;
///
///     let contents = app.fs().read_to_string(Path::new("/path/to/directory/file.txt"))?;
///     println!("{contents}");
///
///     Ok(())
/// }
/// ```
pub trait FsExt<R: Runtime> {
    /// Returns the file system scope, which can be used to dynamically
    /// allow or deny paths at runtime.
    ///
    /// # Panics
    ///
    /// Panics if the plugin is not registered in the app.
    /// Use [`FsExt::try_fs_scope`] if the plugin might not be registered.
    fn fs_scope(&self) -> tauri::fs::Scope;

    /// Returns the file system scope, or `None` if the plugin is not registered in the app.
    fn try_fs_scope(&self) -> Option<tauri::fs::Scope>;

    /// Cross platform file system APIs that also support manipulating Android files.
    fn fs(&self) -> &Fs<R>;
}

impl<R: Runtime, T: Manager<R>> FsExt<R> for T {
    fn fs_scope(&self) -> tauri::fs::Scope {
        self.state::<Scope>().scope.clone()
    }

    fn try_fs_scope(&self) -> Option<tauri::fs::Scope> {
        self.try_state::<Scope>().map(|s| s.scope.clone())
    }

    fn fs(&self) -> &Fs<R> {
        self.state::<Fs<R>>().inner()
    }
}

/// Initializes the plugin.
pub fn init<R: Runtime>() -> TauriPlugin<R, Option<config::Config>> {
    PluginBuilder::<R, Option<config::Config>>::new("fs")
        .invoke_handler(tauri::generate_handler![
            commands::create,
            commands::open,
            commands::copy_file,
            commands::mkdir,
            commands::read_dir,
            commands::read,
            commands::read_file,
            commands::read_text_file,
            commands::read_text_file_lines,
            commands::read_text_file_lines_next,
            commands::remove,
            commands::rename,
            commands::seek,
            commands::stat,
            commands::lstat,
            commands::fstat,
            commands::truncate,
            commands::ftruncate,
            commands::write,
            commands::write_file,
            commands::write_text_file,
            commands::exists,
            commands::size,
            commands::start_accessing_security_scoped_resource,
            commands::stop_accessing_security_scoped_resource,
            commands::take_persistable_bookmark,
            commands::release_persistable_bookmark,
            commands::get_path_from_bookmark,
            #[cfg(feature = "watch")]
            watcher::watch,
        ])
        .setup(|app, api| {
            let require_literal_leading_dot = api
                .config()
                .as_ref()
                .and_then(|c| c.require_literal_leading_dot);
            let scope = Scope {
                require_literal_leading_dot,
                scope_dropped_paths: api
                    .config()
                    .as_ref()
                    .and_then(|c| c.scope_dropped_paths)
                    .unwrap_or(true),
                scope: tauri::fs::Scope::new(
                    app,
                    &FsScope::Scope {
                        allow: Vec::new(),
                        deny: Vec::new(),
                        require_literal_leading_dot,
                    },
                )?,
            };

            #[cfg(target_os = "android")]
            {
                let fs = android::init(app, api)?;
                app.manage(fs);
            }
            #[cfg(target_os = "ios")]
            {
                let fs = ios::init(app, api)?;
                app.manage(fs);
            }
            #[cfg(desktop)]
            app.manage(Fs(app.clone()));

            app.manage(scope);
            app.manage(SecurityScopedResources::new());
            Ok(())
        })
        .on_event(|app, event| {
            if let RunEvent::WindowEvent {
                label: _,
                event: WindowEvent::DragDrop(DragDropEvent::Drop { paths, position: _ }),
                ..
            } = event
            {
                let Some(scope) = app.try_state::<Scope>() else {
                    return;
                };
                if !scope.scope_dropped_paths {
                    return;
                }
                let scope = &scope.scope;
                for path in paths {
                    if path.is_file() {
                        let _ = scope.allow_file(path);
                    } else {
                        let _ = scope.allow_directory(path, true);
                    }
                }
            }
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::OpenOptions;

    #[cfg(not(target_os = "ios"))]
    #[test]
    fn bookmark_path_decodes_and_rejects_unsafe_paths() {
        use super::{FilePath, decode_bookmark_path, encode_bookmark_path};
        use std::str::FromStr;

        let path = FilePath::from_str("file:///tmp/file.txt").unwrap();
        let decoded_bookmark = decode_bookmark_path(&encode_bookmark_path(&path)).unwrap();
        assert_eq!(decoded_bookmark.to_string(), path.to_string());
        assert!(decode_bookmark_path(&b"../outside.txt".to_vec()).is_err());
    }

    #[test]
    fn android_modes_are_valid() {
        let mode = |json: &str| {
            serde_json::from_str::<OpenOptions>(json)
                .unwrap()
                .android_mode()
        };

        // `read` defaults to true when deserialized
        assert_eq!(mode(r#"{}"#), "r");
        assert_eq!(mode(r#"{ "read": false }"#), "r");
        assert_eq!(mode(r#"{ "write": true }"#), "rw");
        assert_eq!(mode(r#"{ "write": true, "truncate": true }"#), "rwt");
        assert_eq!(mode(r#"{ "append": true }"#), "wa");
        assert_eq!(mode(r#"{ "read": false, "write": true }"#), "w");
        assert_eq!(
            mode(r#"{ "read": false, "write": true, "truncate": true }"#),
            "wt"
        );
        assert_eq!(mode(r#"{ "read": false, "append": true }"#), "wa");
        assert_eq!(
            mode(r#"{ "read": false, "write": true, "truncate": true, "append": true }"#),
            "wa"
        );
        assert_eq!(
            mode(r#"{ "read": false, "write": true, "create": true }"#),
            "w"
        );
    }

    #[test]
    fn open_options_ignore_custom_flags_from_ipc() {
        let options: OpenOptions =
            serde_json::from_str(r#"{ "read": true, "customFlags": 512 }"#).unwrap();
        assert!(options.read);
        assert_eq!(options.custom_flags, None);
    }
}

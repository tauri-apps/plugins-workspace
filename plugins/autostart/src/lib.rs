// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

//! Automatically launch your application at startup. Supports Windows, Mac (via Launch Agent, AppleScript or SMAppService), and Linux.

#![doc(
    html_logo_url = "https://github.com/tauri-apps/tauri/raw/dev/app-icon.png",
    html_favicon_url = "https://github.com/tauri-apps/tauri/raw/dev/app-icon.png"
)]
#![cfg(not(any(target_os = "android", target_os = "ios")))]

use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use serde::{Serialize, ser::Serializer};
use tauri::{
    Manager, Runtime, State, command,
    plugin::{Builder as PluginBuilder, TauriPlugin},
};

use std::env::current_exe;

type Result<T> = std::result::Result<T, Error>;

/// The strategy used to register the application for auto start on macOS.
///
/// The builder's default is [`MacosLauncher::LaunchAgent`].
#[derive(Debug, Default, Copy, Clone)]
pub enum MacosLauncher {
    /// Auto start by installing a Launch Agent plist under `~/Library/LaunchAgents`,
    /// which macOS starts automatically at login.
    #[default]
    LaunchAgent,
    /// Auto start by adding a login item through an AppleScript command sent to the
    /// "System Events" application.
    AppleScript,
    /// Auto start by registering the app as a login item with the `SMAppService` API.
    ///
    /// This is the API Apple recommends since macOS 13. The app shows up under
    /// System Settings > General > Login Items, and the user can turn it off there.
    ///
    /// - It needs macOS 13 or later. On older versions the plugin falls back to
    ///   [`MacosLauncher::LaunchAgent`].
    /// - It registers the running app, so the app should run from a code-signed `.app`
    ///   bundle. Apple requires a signed app for `SMAppService`. Test it with a bundled
    ///   app, because the login item is tied to the app that registers it.
    /// - Arguments set with [`Builder::arg`] or [`Builder::args`] are not passed to the
    ///   app, because `SMAppService` cannot pass launch arguments.
    /// - A Launch Agent plist for the same app, left over from an older app version or
    ///   from the fallback before macOS 13, is also handled.
    ///   [`AutoLaunchManager::enable`] and [`AutoLaunchManager::disable`] remove it.
    ///   A login item that [`MacosLauncher::AppleScript`] created is not handled.
    /// - [`AutoLaunchManager::is_enabled`] returns `true` when the login item is enabled
    ///   or a leftover Launch Agent plist exists. It returns `false` while the item waits
    ///   for the user's approval or after the user turned it off in System Settings, as
    ///   long as no such plist exists.
    SMAppService,
}

#[cfg(target_os = "macos")]
impl MacosLauncher {
    fn to_auto_launch(self) -> auto_launch::MacOSLaunchMode {
        match self {
            MacosLauncher::LaunchAgent => auto_launch::MacOSLaunchMode::LaunchAgent,
            MacosLauncher::AppleScript => auto_launch::MacOSLaunchMode::AppleScript,
            MacosLauncher::SMAppService => auto_launch::MacOSLaunchMode::SMAppService,
        }
    }
}

/// The error type of this plugin.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An I/O error, for example while resolving the current executable's path.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// An error forwarded from the underlying `auto_launch` operation, converted to its
    /// string representation.
    #[error("{0}")]
    Anyhow(String),
}

impl Serialize for Error {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.to_string().as_ref())
    }
}

/// Manages the auto start (launch at login) state of the application.
///
/// An instance is created and managed as Tauri state when the plugin is built; access it
/// through [`ManagerExt::autolaunch`].
pub struct AutoLaunchManager {
    auto_launch: AutoLaunch,
    /// With [`MacosLauncher::SMAppService`], a Launch Agent for the same app. It is only
    /// used to find and remove a plist left over from an older app version or from the
    /// fallback before macOS 13.
    #[cfg(target_os = "macos")]
    leftover_launch_agent: Option<AutoLaunch>,
}

// `SMAppService` error codes, as `auto_launch` reports them.
/// `kSMErrorAlreadyRegistered`: registering an app that is already registered.
const SM_ERROR_ALREADY_REGISTERED: u32 = 12;
/// `kSMErrorJobNotFound`: unregistering an app that is not registered.
const SM_ERROR_JOB_NOT_FOUND: u32 = 6;
/// What macOS 26 returned in testing when unregistering an app that was never registered.
const SM_ERROR_NEVER_REGISTERED: u32 = 1;

fn to_error(e: auto_launch::Error) -> Error {
    Error::Anyhow(e.to_string())
}

impl AutoLaunchManager {
    fn new(auto_launch: AutoLaunch) -> Self {
        Self {
            auto_launch,
            #[cfg(target_os = "macos")]
            leftover_launch_agent: None,
        }
    }

    /// Builds the manager for [`MacosLauncher::SMAppService`] from the result of building
    /// with `SMAppService` and a Launch Agent for the same app.
    #[cfg(target_os = "macos")]
    fn with_smappservice(
        smappservice: auto_launch::Result<AutoLaunch>,
        launch_agent: AutoLaunch,
    ) -> auto_launch::Result<Self> {
        match smappservice {
            Ok(auto_launch) => Ok(Self {
                auto_launch,
                leftover_launch_agent: Some(launch_agent),
            }),
            // `auto_launch` refuses to build with `SMAppService` when macOS is older than 13
            // (or its version is unknown). Use the Launch Agent there instead.
            Err(auto_launch::Error::UnsupportedOS) => Ok(Self::new(launch_agent)),
            Err(e) => Err(e),
        }
    }

    /// Removes a leftover Launch Agent plist. Does nothing if there is none.
    fn remove_leftover_launch_agent(&self) -> Result<()> {
        #[cfg(target_os = "macos")]
        if let Some(launch_agent) = &self.leftover_launch_agent {
            launch_agent.disable().map_err(to_error)?;
        }
        Ok(())
    }

    /// Enables auto start, registering the application to launch at login.
    ///
    /// ## Errors
    ///
    /// Returns [`Error::Anyhow`] if the platform-specific registration fails, for example
    /// when the application path does not exist or is not absolute.
    pub fn enable(&self) -> Result<()> {
        match self.auto_launch.enable() {
            // Registering twice may fail with "already registered". The app is enabled.
            Err(auto_launch::Error::SMAppServiceRegistrationFailed(
                SM_ERROR_ALREADY_REGISTERED,
            )) if matches!(self.auto_launch.is_enabled(), Ok(true)) => {}
            result => result.map_err(to_error)?,
        }
        self.remove_leftover_launch_agent()
    }

    /// Disables auto start, removing the application from the list of programs launched at login.
    ///
    /// ## Errors
    ///
    /// Returns [`Error::Anyhow`] if the platform-specific removal fails.
    pub fn disable(&self) -> Result<()> {
        self.remove_leftover_launch_agent()?;
        match self.auto_launch.disable() {
            // On Windows, disabling deletes the app's `Run` registry value, which fails with
            // "not found" when autostart is already disabled. macOS and Linux treat that as a
            // no-op, so do the same here.
            Err(auto_launch::Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            // `SMAppService` fails to unregister an app that is not registered. Treat that as
            // a no-op too, but only for the codes that mean "not registered".
            Err(auto_launch::Error::SMAppServiceUnregistrationFailed(
                SM_ERROR_JOB_NOT_FOUND | SM_ERROR_NEVER_REGISTERED,
            )) if matches!(self.auto_launch.is_enabled(), Ok(false)) => Ok(()),
            result => result.map_err(to_error),
        }
    }

    /// Returns whether auto start is currently enabled for the application.
    ///
    /// ## Errors
    ///
    /// Returns [`Error::Anyhow`] if the platform-specific check fails.
    pub fn is_enabled(&self) -> Result<bool> {
        #[cfg(target_os = "macos")]
        if let Some(launch_agent) = &self.leftover_launch_agent
            && launch_agent.is_enabled().map_err(to_error)?
        {
            return Ok(true);
        }
        self.auto_launch.is_enabled().map_err(to_error)
    }
}

/// Extensions to [`tauri::App`], [`tauri::AppHandle`], [`tauri::WebviewWindow`], [`tauri::Webview`]
/// and [`tauri::Window`] to access the autostart APIs.
pub trait ManagerExt<R: Runtime> {
    /// TODO: Rename these to `autostart` or `auto_start` in v3
    fn autolaunch(&self) -> State<'_, AutoLaunchManager>;
}

impl<R: Runtime, T: Manager<R>> ManagerExt<R> for T {
    /// TODO: Rename these to `autostart` or `auto_start` in v3
    fn autolaunch(&self) -> State<'_, AutoLaunchManager> {
        self.state::<AutoLaunchManager>()
    }
}

#[command]
async fn enable(manager: State<'_, AutoLaunchManager>) -> Result<()> {
    manager.enable()
}

#[command]
async fn disable(manager: State<'_, AutoLaunchManager>) -> Result<()> {
    manager.disable()
}

#[command]
async fn is_enabled(manager: State<'_, AutoLaunchManager>) -> Result<bool> {
    manager.is_enabled()
}

/// Builder for the autostart plugin, used to configure the startup arguments, application
/// name, and — on macOS — the launch strategy before calling [`Builder::build`].
#[derive(Default)]
pub struct Builder {
    #[cfg(target_os = "macos")]
    macos_launcher: MacosLauncher,
    args: Vec<String>,
    app_name: Option<String>,
}

impl Builder {
    /// Create a new auto start builder with default settings
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an argument to pass to your app on startup.
    ///
    /// ## Examples
    ///
    /// ```
    /// tauri_plugin_autostart::Builder::new()
    ///     .arg("--from-autostart")
    ///     .arg("--hey");
    /// ```
    pub fn arg<S: Into<String>>(mut self, arg: S) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Adds multiple arguments to pass to your app on startup.
    ///
    /// ## Examples
    ///
    /// ```
    /// tauri_plugin_autostart::Builder::new().args(["--from-autostart", "--hey"]);
    /// ```
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for arg in args {
            self = self.arg(arg);
        }
        self
    }

    /// Sets the strategy used to enable auto start on macOS: a Launch Agent, AppleScript,
    /// or `SMAppService` (macOS 13+). See [`MacosLauncher`] for the differences.
    ///
    /// The builder's default is [`MacosLauncher::LaunchAgent`].
    ///
    /// ## Examples
    ///
    /// ```
    /// # #[cfg(target_os = "macos")]
    /// tauri_plugin_autostart::Builder::new()
    ///     .macos_launcher(tauri_plugin_autostart::MacosLauncher::SMAppService);
    /// ```
    #[cfg(target_os = "macos")]
    pub fn macos_launcher(mut self, macos_launcher: MacosLauncher) -> Self {
        self.macos_launcher = macos_launcher;
        self
    }

    /// Sets the app name to be used for the auto start entry.
    ///
    /// With [`MacosLauncher::SMAppService`], macOS names the login item after the app
    /// bundle. The name set here is only used for the Launch Agent plist.
    ///
    /// ## Examples
    ///
    /// ```
    /// tauri_plugin_autostart::Builder::new().app_name("My Custom Name");
    /// ```
    pub fn app_name<S: Into<String>>(mut self, app_name: S) -> Self {
        self.app_name = Some(app_name.into());
        self
    }

    /// Builds the autostart [`TauriPlugin`] with the configured options.
    ///
    /// On setup, it resolves the current executable's path (or the AppImage path on Linux,
    /// when available) and manages an [`AutoLaunchManager`] built from it, so that
    /// [`ManagerExt::autolaunch`] can be used from anywhere in the application.
    pub fn build<R: Runtime>(self) -> TauriPlugin<R> {
        PluginBuilder::new("autostart")
            .invoke_handler(tauri::generate_handler![enable, disable, is_enabled])
            .setup(move |app, _api| {
                let mut builder = AutoLaunchBuilder::new();

                let app_name = self
                    .app_name
                    .as_ref()
                    .unwrap_or_else(|| &app.package_info().name);
                builder.set_app_name(app_name);

                builder.set_args(&self.args);

                let current_exe = current_exe()?;

                #[cfg(any(windows, target_os = "freebsd"))]
                builder.set_app_path(&current_exe.display().to_string());

                #[cfg(target_os = "macos")]
                {
                    builder.set_macos_launch_mode(self.macos_launcher.to_auto_launch());
                    // on macOS, current_exe gives path to /Applications/Example.app/MacOS/Example
                    // but this results in seeing a Unix Executable in macOS login items
                    // It must be: /Applications/Example.app
                    // If it didn't find exactly a single occurance of .app, it will default to
                    // exe path to not break it.
                    // SMAppService ignores the path and registers the running app. It keeps
                    // the exe path for the Launch Agent built below.
                    let exe_path = current_exe.canonicalize()?.display().to_string();
                    let parts: Vec<&str> = exe_path.split(".app/").collect();
                    let app_path = if parts.len() == 2
                        && matches!(self.macos_launcher, MacosLauncher::AppleScript)
                    {
                        format!("{}.app", parts.first().unwrap())
                    } else {
                        exe_path
                    };
                    builder.set_app_path(&app_path);
                }

                #[cfg(target_os = "linux")]
                if let Some(appimage) = app
                    .env()
                    .appimage
                    .and_then(|p| p.to_str().map(|s| s.to_string()))
                {
                    builder.set_app_path(&appimage);
                } else {
                    builder.set_app_path(&current_exe.display().to_string());
                }

                let built = builder.build();

                // SMAppService also needs a Launch Agent for the same app, as the fallback
                // before macOS 13 and to clean up a leftover plist.
                #[cfg(target_os = "macos")]
                if matches!(self.macos_launcher, MacosLauncher::SMAppService) {
                    builder.set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);
                    let launch_agent = builder.build().map_err(|e| e.to_string())?;
                    app.manage(
                        AutoLaunchManager::with_smappservice(built, launch_agent)
                            .map_err(|e| e.to_string())?,
                    );
                    return Ok(());
                }

                app.manage(AutoLaunchManager::new(built.map_err(|e| e.to_string())?));
                Ok(())
            })
            .build()
    }
}

/// Initializes the plugin.
///
/// `args` - are passed to your app on startup. They are not passed with
/// [`MacosLauncher::SMAppService`] on macOS 13 and later.
pub fn init<R: Runtime>(
    #[allow(unused)] macos_launcher: MacosLauncher,
    args: Option<Vec<&'static str>>,
) -> TauriPlugin<R> {
    let mut builder = Builder::new();
    if let Some(args) = args {
        builder = builder.args(args)
    }
    #[cfg(target_os = "macos")]
    {
        builder = builder.macos_launcher(macos_launcher);
    }
    builder.build()
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn auto_launch(mode: auto_launch::MacOSLaunchMode) -> AutoLaunch {
        AutoLaunch::new(
            "app",
            "/Applications/app.app/Contents/MacOS/app",
            mode,
            &["--flag"],
            &[] as &[&str],
            "",
        )
    }

    #[test]
    fn smappservice_keeps_launch_agent_for_leftovers() {
        let smappservice = auto_launch(auto_launch::MacOSLaunchMode::SMAppService);
        let launch_agent = auto_launch(auto_launch::MacOSLaunchMode::LaunchAgent);
        let manager =
            AutoLaunchManager::with_smappservice(Ok(smappservice.clone()), launch_agent.clone())
                .unwrap();
        assert_eq!(manager.auto_launch, smappservice);
        assert_eq!(manager.leftover_launch_agent, Some(launch_agent));
    }

    #[test]
    fn smappservice_falls_back_to_launch_agent_on_unsupported_os() {
        let launch_agent = auto_launch(auto_launch::MacOSLaunchMode::LaunchAgent);
        let manager = AutoLaunchManager::with_smappservice(
            Err(auto_launch::Error::UnsupportedOS),
            launch_agent.clone(),
        )
        .unwrap();
        assert_eq!(manager.auto_launch, launch_agent);
        assert_eq!(manager.leftover_launch_agent, None);
    }

    #[test]
    fn smappservice_keeps_other_build_errors() {
        let launch_agent = auto_launch(auto_launch::MacOSLaunchMode::LaunchAgent);
        let result = AutoLaunchManager::with_smappservice(
            Err(auto_launch::Error::AppPathNotSpecified),
            launch_agent,
        );
        assert!(matches!(
            result,
            Err(auto_launch::Error::AppPathNotSpecified)
        ));
    }

    #[test]
    fn smappservice_maps_to_auto_launch_mode() {
        assert_eq!(
            MacosLauncher::SMAppService.to_auto_launch(),
            auto_launch::MacOSLaunchMode::SMAppService
        );
    }
}

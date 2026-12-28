// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use std::{
    collections::HashMap,
    marker::PhantomData,
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::de::DeserializeOwned;
use tauri::{
    AppHandle, Runtime,
    ipc::{Channel, InvokeResponseBody},
    plugin::{PermissionState, PluginApi},
};

use crate::models::*;

// Each platform has the same functions and `Watcher`, the rest is shared here.
#[cfg_attr(windows, path = "desktop/windows.rs")]
#[cfg_attr(not(windows), path = "desktop/unsupported.rs")]
mod platform;

pub fn init<R: Runtime, C: DeserializeOwned>(
    _app: &AppHandle<R>,
    _api: PluginApi<R, C>,
) -> crate::Result<Geolocation<R>> {
    Ok(Geolocation {
        watchers: Mutex::default(),
        _runtime: PhantomData,
    })
}

/// Access to the geolocation APIs.
///
/// Only implemented on Windows. On Linux and macOS, positions are zeroed, watchers never report one and permissions stay in the [`Prompt`](PermissionState::Prompt) state.
pub struct Geolocation<R: Runtime> {
    /// The running watchers by the id of their channel.
    watchers: Mutex<HashMap<u32, platform::Watcher>>,
    _runtime: PhantomData<fn() -> R>,
}

impl<R: Runtime> Geolocation<R> {
    /// Returns the device's current [`Position`]. Errors if the user or the system denies access to the location, or if no position is found within the `timeout`.
    ///
    /// Blocks until then, so don't call it on the main thread.
    pub fn get_current_position(
        &self,
        options: Option<PositionOptions>,
    ) -> crate::Result<Position> {
        platform::current_position(&options.unwrap_or(PositionOptions {
            enable_high_accuracy: false,
            timeout: 10_000,
            maximum_age: 0,
        }))
    }

    /// Register a position watcher. This method returns an id to use in `clear_watch`.
    pub fn watch_position<F: Fn(WatchEvent) + Send + Sync + 'static>(
        &self,
        options: PositionOptions,
        callback: F,
    ) -> crate::Result<u32> {
        let channel = Channel::new(move |event| {
            let payload = match event {
                InvokeResponseBody::Json(payload) => serde_json::from_str::<WatchEvent>(&payload)
                    .unwrap_or_else(|error| {
                        WatchEvent::Error(format!(
                            "Couldn't deserialize watch event payload: `{error}`"
                        ))
                    }),
                _ => WatchEvent::Error("Unexpected watch event payload.".to_string()),
            };

            callback(payload);

            Ok(())
        });
        let id = channel.id();

        self.watch_position_inner(options, channel)?;

        Ok(id)
    }

    pub(crate) fn watch_position_inner(
        &self,
        options: PositionOptions,
        channel: Channel,
    ) -> crate::Result<()> {
        let id = channel.id();
        let watcher = platform::Watcher::start(&options, move |event| send(&channel, &event))?;
        self.watchers().insert(id, watcher);
        Ok(())
    }

    /// Removes the position watcher registered with the given `channel_id`, as returned by [`Self::watch_position`]. Does nothing if there is none.
    pub fn clear_watch(&self, channel_id: u32) -> crate::Result<()> {
        let watcher = self.watchers().remove(&channel_id);
        watcher.map_or(Ok(()), platform::Watcher::stop)
    }

    /// Returns the current [`PermissionStatus`] without prompting the user. Both permissions have the same state.
    pub fn check_permissions(&self) -> crate::Result<PermissionStatus> {
        platform::check_permission().map(permission_status)
    }

    /// Requests access to the location and returns the resulting [`PermissionStatus`]. Desktop platforms have a single location permission, so both have the same state whichever are requested.
    ///
    /// Blocks while the user is prompted, so don't call it on the main thread.
    pub fn request_permissions(
        &self,
        _permissions: Option<Vec<PermissionType>>,
    ) -> crate::Result<PermissionStatus> {
        platform::request_permission().map(permission_status)
    }

    fn watchers(&self) -> MutexGuard<'_, HashMap<u32, platform::Watcher>> {
        self.watchers.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn permission_status(state: PermissionState) -> PermissionStatus {
    PermissionStatus {
        location: state,
        coarse_location: state,
    }
}

fn send(channel: &Channel, event: &WatchEvent) {
    let sent = serde_json::to_string(event)
        .map_err(tauri::Error::from)
        .and_then(|event| channel.send(InvokeResponseBody::Json(event)));
    if let Err(error) = sent {
        log::error!("failed to send watch event: {error}");
    }
}

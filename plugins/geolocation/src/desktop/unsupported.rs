// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

//! Placeholders for the platforms without an implementation.

use tauri::plugin::PermissionState;

use crate::models::*;

pub fn current_position(_options: &PositionOptions) -> crate::Result<Position> {
    Ok(Position::default())
}

pub struct Watcher;

impl Watcher {
    pub fn start(
        _options: &PositionOptions,
        _on_event: impl Fn(WatchEvent) + Clone + Send + 'static,
    ) -> crate::Result<Self> {
        Ok(Self)
    }

    pub fn stop(self) -> crate::Result<()> {
        Ok(())
    }
}

pub fn check_permission() -> crate::Result<PermissionState> {
    Ok(PermissionState::default())
}

pub fn request_permission() -> crate::Result<PermissionState> {
    Ok(PermissionState::default())
}

// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

// A store file that couldn't be read or parsed loaded as an empty store,
// and the next save (at the latest the one on exit) overwrote it.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde_json::json;
use tauri::{
    App,
    test::{MockRuntime, mock_builder, mock_context, noop_assets},
};
use tauri_plugin_store::{Error, Store, StoreBuilder};

fn app() -> App<MockRuntime> {
    mock_builder()
        .plugin(tauri_plugin_store::Builder::new().build())
        .build(mock_context(noop_assets()))
        .unwrap()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("tauri-plugin-store-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn store(app: &App<MockRuntime>, path: &Path) -> Arc<Store<MockRuntime>> {
    StoreBuilder::new(app, path)
        .disable_auto_save()
        .build()
        .unwrap()
}

#[test]
fn store_file_that_does_not_parse_is_not_overwritten() {
    let app = app();
    let dir = temp_dir("unparsable");
    let path = dir.join("store.json");
    fs::write(&path, r#"{ "key": "#).unwrap();
    let store = store(&app, &path);

    store.set("key", "value");

    assert!(matches!(store.save(), Err(Error::LoadFailed(_))));
    assert_eq!(fs::read_to_string(&path).unwrap(), r#"{ "key": "#);

    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn store_file_that_cannot_be_read_is_not_overwritten() {
    use std::os::unix::fs::PermissionsExt;

    let app = app();
    let dir = temp_dir("unreadable");
    let path = dir.join("store.json");
    fs::write(&path, r#"{ "key": "value" }"#).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        // running as root
        let _ = fs::remove_dir_all(dir);
        return;
    }
    let store = store(&app, &path);

    store.set("other-key", "value");
    let result = store.save();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

    assert!(matches!(result, Err(Error::LoadFailed(_))));
    assert_eq!(fs::read_to_string(&path).unwrap(), r#"{ "key": "value" }"#);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn store_saves_again_after_a_successful_reload() {
    let app = app();
    let dir = temp_dir("reload");
    let path = dir.join("store.json");
    fs::write(&path, "not json").unwrap();
    let store = store(&app, &path);
    assert!(matches!(store.save(), Err(Error::LoadFailed(_))));

    fs::write(&path, r#"{ "key": "value" }"#).unwrap();
    store.reload().unwrap();
    store.set("other-key", "value");
    store.save().unwrap();

    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved, json!({ "key": "value", "other-key": "value" }));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn create_new_starts_over_and_saves() {
    let app = app();
    let dir = temp_dir("create-new");
    let path = dir.join("store.json");
    fs::write(&path, "not json").unwrap();
    let store = StoreBuilder::new(&app, &path)
        .disable_auto_save()
        .create_new()
        .build()
        .unwrap();

    store.set("key", "value");
    store.save().unwrap();

    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved, json!({ "key": "value" }));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn missing_store_file_is_a_new_store() {
    let app = app();
    let dir = temp_dir("missing");
    let path = dir.join("store.json");
    let store = store(&app, &path);

    store.set("key", "value");
    store.save().unwrap();

    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved, json!({ "key": "value" }));

    let _ = fs::remove_dir_all(dir);
}

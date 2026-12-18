// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

// Saving used to truncate the store file and then write it,
// so a crash or a power loss mid-save left an empty or zeroed file.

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
use tauri_plugin_store::{Store, StoreBuilder};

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

fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn save_replaces_the_file_and_leaves_no_temp_file() {
    let app = app();
    let dir = temp_dir("replace");
    let path = dir.join("store.json");
    let store = store(&app, &path);

    store.set("key", "old");
    store.save().unwrap();
    store.set("key", "new");
    store.save().unwrap();

    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved, json!({ "key": "new" }));
    assert_eq!(file_names(&dir), ["store.json"]);

    let _ = fs::remove_dir_all(dir);
}

// a rename swaps in a new file, while an in-place write keeps the old one
#[cfg(unix)]
#[test]
fn save_does_not_write_into_the_existing_file() {
    use std::os::unix::fs::MetadataExt;

    let app = app();
    let dir = temp_dir("rename");
    let path = dir.join("store.json");
    let store = store(&app, &path);

    store.set("key", "old");
    store.save().unwrap();
    let old_inode = fs::metadata(&path).unwrap().ino();
    store.set("key", "new");
    store.save().unwrap();

    assert_ne!(fs::metadata(&path).unwrap().ino(), old_inode);

    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn save_keeps_the_file_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let app = app();
    let dir = temp_dir("permissions");
    let path = dir.join("store.json");
    let store = store(&app, &path);

    store.set("key", "old");
    store.save().unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    store.set("key", "new");
    store.save().unwrap();

    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );

    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn save_keeps_a_symlinked_store_file_a_symlink() {
    let app = app();
    let dir = temp_dir("symlink");
    let target = dir.join("target.json");
    let link = dir.join("store.json");
    fs::write(&target, "{}").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let store = store(&app, &link);

    store.set("key", "value");
    store.save().unwrap();

    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
    assert_eq!(saved, json!({ "key": "value" }));

    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn save_creates_the_target_of_a_dangling_symlink() {
    let app = app();
    let dir = temp_dir("dangling-symlink");
    let link = dir.join("store.json");
    std::os::unix::fs::symlink("target.json", &link).unwrap();
    let store = store(&app, &link);

    store.set("key", "value");
    store.save().unwrap();

    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("target.json")).unwrap()).unwrap();
    assert_eq!(saved, json!({ "key": "value" }));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn failed_save_removes_its_temp_file() {
    let app = app();
    let dir = temp_dir("failed");
    let path = dir.join("store.json");
    // a non-empty directory where the file should be, so the rename fails
    fs::create_dir(&path).unwrap();
    fs::write(path.join("file"), "").unwrap();
    let store = store(&app, &path);

    store.set("key", "value");

    assert!(store.save().is_err());
    assert_eq!(file_names(&dir), ["store.json"]);

    let _ = fs::remove_dir_all(dir);
}

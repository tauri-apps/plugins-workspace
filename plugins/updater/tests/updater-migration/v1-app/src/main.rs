// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// tauri v1 links the import libraries of windows 0.37/0.39, which map
// WaitOnAddress and WakeByAddress* to vertdll.dll (the VBS enclave runtime).
// link.exe binds std's calls to them to the first import library that defines
// them, so the app called vertdll's versions, which crash outside an enclave on
// current Windows builds. Referencing them from the app itself, with
// synchronization.lib linked before the dependencies' libraries, binds them to
// api-ms-win-core-synch-l1-2-0.dll instead.
#[cfg(windows)]
mod synch_imports {
    use std::ffi::c_void;

    #[link(name = "synchronization")]
    extern "system" {
        fn WaitOnAddress(
            address: *const c_void,
            compare_address: *const c_void,
            address_size: usize,
            milliseconds: u32,
        ) -> i32;
        fn WakeByAddressSingle(address: *const c_void);
        fn WakeByAddressAll(address: *const c_void);
    }

    #[used]
    static IMPORTS: (
        unsafe extern "system" fn(*const c_void, *const c_void, usize, u32) -> i32,
        unsafe extern "system" fn(*const c_void),
        unsafe extern "system" fn(*const c_void),
    ) = (WaitOnAddress, WakeByAddressSingle, WakeByAddressAll);
}

fn main() {
    let mut context = tauri::generate_context!();
    if std::env::var("TARGET").unwrap_or_default() == "nsis" {
        // /D sets the default installation directory ($INSTDIR),
        // overriding InstallDir and InstallDirRegKey.
        // It must be the last parameter used in the command line and must not contain any quotes, even if the path contains spaces.
        // Only absolute paths are supported.
        // NOTE: we only need this because this is an integration test and we don't want to install the app in the programs folder
        context.config_mut().tauri.updater.windows.installer_args = vec![format!(
            "/D={}",
            tauri::utils::platform::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .display()
        )];
    }
    tauri::Builder::default()
        .setup(|app| {
            println!("version={}", app.package_info().version);
            let handle = app.handle();
            tauri::async_runtime::spawn(async move {
                match handle.updater().check().await {
                    Ok(update) => {
                        if update.is_update_available() {
                            if let Err(e) = update.download_and_install().await {
                                println!("{e}");
                                std::process::exit(1);
                            }
                            std::process::exit(0);
                        }
                        std::process::exit(2);
                    }
                    Err(e) => {
                        println!("{e}");
                        std::process::exit(1);
                    }
                }
            });
            Ok(())
        })
        .run(context)
        .expect("error while running tauri application");
}

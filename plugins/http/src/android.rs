// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use jni::{EnvUnowned, errors::ThrowRuntimeExAndDefault, jni_mangle, objects::JObject};
use serde::de::DeserializeOwned;
use tauri::{
    Runtime,
    plugin::{PluginApi, mobile::PluginInvokeError},
};

pub fn init<R: Runtime, C: DeserializeOwned>(
    api: PluginApi<R, C>,
) -> Result<(), PluginInvokeError> {
    api.register_android_plugin("app.tauri.http", "HttpPlugin")?;
    Ok(())
}

#[jni_mangle("app.tauri.http.HttpPlugin")]
pub fn init_rustls_verifier<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _this: JObject<'local>,
    context: JObject<'local>,
) {
    unowned_env
        .with_env(|env| rustls_platform_verifier::android::init_with_env(env, context))
        .resolve::<ThrowRuntimeExAndDefault>();
}

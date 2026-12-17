// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use crate::{Result, Update, UpdaterBuilder, UpdaterExt};

use http::{HeaderMap, HeaderName, HeaderValue};
use serde::Serialize;
use tauri::{Manager, Resource, ResourceId, Runtime, Webview, ipc::Channel};

use std::{str::FromStr, time::Duration};
use url::Url;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", content = "data")]
pub enum DownloadEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        content_length: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        chunk_length: usize,
    },
    Finished,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Metadata {
    rid: ResourceId,
    current_version: String,
    version: String,
    date: Option<String>,
    body: Option<String>,
    raw_json: serde_json::Value,
}

struct DownloadedBytes(pub Vec<u8>);
impl Resource for DownloadedBytes {}

fn configure_check_builder(
    mut builder: UpdaterBuilder,
    headers: Option<Vec<(String, String)>>,
    timeout: Option<u64>,
    proxy: Option<String>,
    no_proxy: Option<bool>,
    target: Option<String>,
) -> Result<UpdaterBuilder> {
    if let Some(headers) = headers {
        for (k, v) in headers {
            builder = builder.header(k, v)?;
        }
    }
    if let Some(timeout) = timeout {
        builder = builder.timeout(Duration::from_millis(timeout));
    }
    if no_proxy == Some(true) {
        builder = builder.no_proxy();
    } else if let Some(ref proxy) = proxy {
        let url = Url::parse(proxy.as_str())?;
        builder = builder.proxy(url);
    }
    if let Some(target) = target {
        builder = builder.target(target);
    }
    Ok(builder)
}

#[tauri::command]
pub(crate) async fn check<R: Runtime>(
    webview: Webview<R>,
    headers: Option<Vec<(String, String)>>,
    timeout: Option<u64>,
    proxy: Option<String>,
    no_proxy: Option<bool>,
    target: Option<String>,
) -> Result<Option<Metadata>> {
    let builder = configure_check_builder(
        webview.updater_builder(),
        headers,
        timeout,
        proxy,
        no_proxy,
        target,
    )?;

    let updater = builder.build()?;
    let update = updater.check().await?;

    if let Some(update) = update {
        let formatted_date = if let Some(date) = update.date {
            let formatted_date = date
                .format(&time::format_description::well_known::Rfc3339)
                .map_err(|_| crate::Error::FormatDate)?;
            Some(formatted_date)
        } else {
            None
        };
        let metadata = Metadata {
            current_version: update.current_version.clone(),
            version: update.version.clone(),
            date: formatted_date,
            body: update.body.clone(),
            raw_json: update.raw_json.clone(),
            rid: webview.resources_table().add(update),
        };
        Ok(Some(metadata))
    } else {
        Ok(None)
    }
}

#[tauri::command]
pub(crate) async fn download<R: Runtime>(
    webview: Webview<R>,
    rid: ResourceId,
    on_event: Channel<DownloadEvent>,
    headers: Option<Vec<(String, String)>>,
    timeout: Option<u64>,
) -> Result<ResourceId> {
    let update = webview.resources_table().get::<Update>(rid)?;

    let mut update = (*update).clone();

    if let Some(headers) = headers {
        let mut map = HeaderMap::new();
        for (k, v) in headers {
            map.append(HeaderName::from_str(&k)?, HeaderValue::from_str(&v)?);
        }
        update.headers = map;
    }

    if let Some(timeout) = timeout {
        update.timeout = Some(Duration::from_millis(timeout));
    }

    let mut first_chunk = true;
    let bytes = update
        .download(
            |chunk_length, content_length| {
                if first_chunk {
                    first_chunk = !first_chunk;
                    let _ = on_event.send(DownloadEvent::Started { content_length });
                }
                let _ = on_event.send(DownloadEvent::Progress { chunk_length });
            },
            || {
                let _ = on_event.send(DownloadEvent::Finished);
            },
        )
        .await?;

    Ok(webview.resources_table().add(DownloadedBytes(bytes)))
}

#[tauri::command]
pub(crate) async fn install<R: Runtime>(
    webview: Webview<R>,
    update_rid: ResourceId,
    bytes_rid: ResourceId,
    restart_after_install: Option<bool>,
) -> Result<()> {
    let update = webview.resources_table().get::<Update>(update_rid)?;
    let bytes = webview
        .resources_table()
        .get::<DownloadedBytes>(bytes_rid)?;

    if let Some(restart_after_install) = restart_after_install {
        let update = (*update).clone();
        update
            .restart_after_install(restart_after_install)
            .install(&bytes.0)?;
    } else {
        update.install(&bytes.0)?;
    }

    let _ = webview.resources_table().close(bytes_rid);
    Ok(())
}

#[tauri::command]
pub(crate) async fn download_and_install<R: Runtime>(
    webview: Webview<R>,
    rid: ResourceId,
    on_event: Channel<DownloadEvent>,
    headers: Option<Vec<(String, String)>>,
    timeout: Option<u64>,
    restart_after_install: Option<bool>,
) -> Result<()> {
    let update = webview.resources_table().get::<Update>(rid)?;

    let mut update = (*update).clone();

    if let Some(headers) = headers {
        let mut map = HeaderMap::new();
        for (k, v) in headers {
            map.append(HeaderName::from_str(&k)?, HeaderValue::from_str(&v)?);
        }
        update.headers = map;
    }

    if let Some(timeout) = timeout {
        update.timeout = Some(Duration::from_millis(timeout));
    }

    if let Some(restart_after_install) = restart_after_install {
        update = update.restart_after_install(restart_after_install);
    }

    let mut first_chunk = true;

    update
        .download_and_install(
            |chunk_length, content_length| {
                if first_chunk {
                    first_chunk = !first_chunk;
                    let _ = on_event.send(DownloadEvent::Started { content_length });
                }
                let _ = on_event.send(DownloadEvent::Progress { chunk_length });
            },
            || {
                let _ = on_event.send(DownloadEvent::Finished);
            },
        )
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;
    use serde_json::json;

    fn test_manifest() -> serde_json::Value {
        json!({
            "version": "2.0.0",
            "notes": "Test release",
            "pub_date": "2025-01-01T00:00:00Z",
            "platforms": {
                "test-target": {
                    "url": "https://example.invalid/package",
                    "signature": "dGVzdA=="
                }
            }
        })
    }

    fn base_builder() -> UpdaterBuilder {
        let app = tauri::test::mock_app();
        UpdaterBuilder::new(app.handle(), Config::default())
            .target("test-target")
            .executable_path("runtime-path/app")
            .endpoints(vec!["https://example.invalid/update".parse().unwrap()])
            .unwrap()
    }

    fn resolved_update(proxy: Option<String>, no_proxy: Option<bool>) -> Result<Update> {
        let updater =
            configure_check_builder(base_builder(), None, None, proxy, no_proxy, None)?.build()?;
        Ok(updater.restore_update(test_manifest())?.unwrap())
    }

    #[test]
    fn configure_check_builder_defaults_keep_proxy_unset() {
        let update = resolved_update(None, None).unwrap();
        assert!(!update.no_proxy);
        assert!(update.proxy.is_none());
    }

    #[test]
    fn configure_check_builder_sets_no_proxy() {
        let update = resolved_update(None, Some(true)).unwrap();
        assert!(update.no_proxy);
        assert!(update.proxy.is_none());
    }

    #[test]
    fn configure_check_builder_no_proxy_takes_precedence_over_proxy() {
        for proxy in [
            Some("http://proxy.invalid:8080".to_string()),
            Some(String::new()),
            Some("not-a-valid-url".to_string()),
        ] {
            let update = resolved_update(proxy, Some(true)).unwrap();
            assert!(update.no_proxy);
            assert!(update.proxy.is_none());
        }
    }

    #[test]
    fn configure_check_builder_uses_proxy_when_no_proxy_is_not_enabled() {
        for no_proxy in [None, Some(false)] {
            let update =
                resolved_update(Some("http://proxy.invalid:8080".to_string()), no_proxy).unwrap();
            assert!(!update.no_proxy);
            assert_eq!(
                update.proxy.as_ref().map(Url::as_str),
                Some("http://proxy.invalid:8080/")
            );
        }
    }

    #[test]
    fn configure_check_builder_rejects_invalid_proxy_when_no_proxy_is_not_enabled() {
        for no_proxy in [None, Some(false)] {
            let err = resolved_update(Some("not-a-valid-url".to_string()), no_proxy).err();
            assert!(matches!(err, Some(crate::Error::UrlParse(_))));
        }
    }
}

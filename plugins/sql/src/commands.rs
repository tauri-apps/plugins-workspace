// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use std::{any::type_name, sync::Arc};

use indexmap::IndexMap;
use serde_json::Value as JsonValue;
use sqlx::migrate::Migrator;
use tauri::{AppHandle, Manager, ResourceId, Runtime, State, Webview, command};

use crate::{
    ActiveTransactions, DbInstances, DbPool, Error, LastInsertId, Migrations,
    wrapper::DbTransaction,
};

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct LoadOptions {
    pub auto_create: bool,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self { auto_create: true }
    }
}

#[command]
pub(crate) async fn load<R: Runtime>(
    app: AppHandle<R>,
    db_instances: State<'_, DbInstances>,
    migrations: State<'_, Migrations>,
    db: String,
    options: Option<LoadOptions>,
) -> Result<String, crate::Error> {
    let options = options.unwrap_or_default();
    let pool = DbPool::connect(&db, &app, options.auto_create).await?;

    if let Some(migrations) = migrations.0.lock().await.remove(&db) {
        let migrator = Migrator::new(migrations).await?;
        pool.migrate(&migrator).await?;
    }

    db_instances.0.write().await.insert(db.clone(), pool);

    Ok(db)
}

pub(crate) fn take_webview_transactions<R: Runtime>(
    webview: &Webview<R>,
) -> Vec<Arc<DbTransaction>> {
    let mut resources = webview.resources_table();
    let tx_type = type_name::<DbTransaction>();
    let rids: Vec<ResourceId> = resources
        .names()
        .filter_map(|(rid, name)| (name == tx_type).then_some(rid))
        .collect();

    rids.into_iter()
        .filter_map(|rid| resources.take::<DbTransaction>(rid).ok())
        .collect()
}

pub(crate) async fn abort_app_transactions<R: Runtime>(
    app: &AppHandle<R>,
    db_filter: Option<&[String]>,
) {
    let Some(active) = app.try_state::<ActiveTransactions>() else {
        return;
    };
    let txs = active.take(db_filter);

    for tx in txs {
        tx.abort().await;
    }
}

pub(crate) fn abort_webview_transactions<R: Runtime>(webview: &Webview<R>) {
    let txs = take_webview_transactions(webview);
    if txs.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        for tx in txs {
            tx.abort().await;
        }
    });
}

/// Allows the database connection(s) to be closed; if no database
/// name is passed in then _all_ database connection pools will be
/// shut down.
#[command]
pub(crate) async fn close<R: Runtime>(
    app: AppHandle<R>,
    db_instances: State<'_, DbInstances>,
    db: Option<String>,
) -> Result<bool, crate::Error> {
    let targets: Vec<(String, DbPool)> = {
        let instances = db_instances.0.read().await;

        let pool_names = if let Some(db) = db {
            vec![db]
        } else {
            instances.keys().cloned().collect()
        };

        pool_names
            .into_iter()
            .map(|name| {
                let pool = instances
                    .get(&name)
                    .cloned()
                    .ok_or_else(|| Error::DatabaseNotLoaded(name.clone()))?;
                Ok((name, pool))
            })
            .collect::<Result<Vec<_>, crate::Error>>()?
    };

    let target_names: Vec<String> = targets.iter().map(|(name, _)| name.clone()).collect();
    abort_app_transactions(&app, Some(&target_names)).await;

    for (_, pool) in targets {
        pool.close().await;
    }

    Ok(true)
}

/// Execute a command against the database
#[command]
pub(crate) async fn execute<R: Runtime>(
    webview: Webview<R>,
    db_instances: State<'_, DbInstances>,
    db: String,
    query: String,
    values: Vec<JsonValue>,
    rid: Option<ResourceId>,
) -> Result<(u64, LastInsertId), crate::Error> {
    if let Some(rid) = rid {
        let tx = {
            let resources = webview.resources_table();
            resources
                .get::<DbTransaction>(rid)
                .map_err(|_| Error::TransactionNotFound(rid))?
        };
        if tx.db() != db {
            return Err(Error::TransactionNotFound(rid));
        }
        let result = tx.execute(rid, query, values).await;
        if matches!(result, Err(Error::TransactionNotFound(_))) {
            let _ = webview.resources_table().take::<DbTransaction>(rid);
        }
        return result;
    }

    let pool = {
        let instances = db_instances.0.read().await;
        instances
            .get(&db)
            .cloned()
            .ok_or(Error::DatabaseNotLoaded(db))?
    };
    pool.execute(query, values).await
}

#[command]
pub(crate) async fn select<R: Runtime>(
    webview: Webview<R>,
    db_instances: State<'_, DbInstances>,
    db: String,
    query: String,
    values: Vec<JsonValue>,
    rid: Option<ResourceId>,
) -> Result<Vec<IndexMap<String, JsonValue>>, crate::Error> {
    if let Some(rid) = rid {
        let tx = {
            let resources = webview.resources_table();
            resources
                .get::<DbTransaction>(rid)
                .map_err(|_| Error::TransactionNotFound(rid))?
        };
        if tx.db() != db {
            return Err(Error::TransactionNotFound(rid));
        }
        let result = tx.select(rid, query, values).await;
        if matches!(result, Err(Error::TransactionNotFound(_))) {
            let _ = webview.resources_table().take::<DbTransaction>(rid);
        }
        return result;
    }

    let pool = {
        let instances = db_instances.0.read().await;
        instances
            .get(&db)
            .cloned()
            .ok_or(Error::DatabaseNotLoaded(db))?
    };
    pool.select(query, values).await
}

#[command]
pub(crate) async fn begin_transaction<R: Runtime>(
    webview: Webview<R>,
    db_instances: State<'_, DbInstances>,
    active_transactions: State<'_, ActiveTransactions>,
    db: String,
) -> Result<ResourceId, crate::Error> {
    let pool = {
        let instances = db_instances.0.read().await;
        instances
            .get(&db)
            .cloned()
            .ok_or_else(|| Error::DatabaseNotLoaded(db.clone()))?
    };
    let tx = Arc::new(pool.begin(db).await?);
    active_transactions.register(&tx);
    Ok(webview.resources_table().add_arc(tx))
}

#[command]
pub(crate) async fn commit_transaction<R: Runtime>(
    webview: Webview<R>,
    rid: ResourceId,
) -> Result<(), crate::Error> {
    let tx = {
        let mut resources = webview.resources_table();
        resources
            .take::<DbTransaction>(rid)
            .map_err(|_| Error::TransactionNotFound(rid))?
    };
    tx.commit(rid).await
}

#[command]
pub(crate) async fn rollback_transaction<R: Runtime>(
    webview: Webview<R>,
    rid: ResourceId,
) -> Result<(), crate::Error> {
    let tx = {
        let mut resources = webview.resources_table();
        resources
            .take::<DbTransaction>(rid)
            .map_err(|_| Error::TransactionNotFound(rid))?
    };
    tx.rollback(rid).await
}

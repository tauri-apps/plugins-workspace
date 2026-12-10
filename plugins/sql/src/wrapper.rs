// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

#[cfg(feature = "sqlite")]
use std::fs::create_dir_all;

use indexmap::IndexMap;
use serde_json::Value as JsonValue;
#[cfg(any(feature = "sqlite", feature = "mysql", feature = "postgres"))]
use sqlx::{Column, Executor, Pool, Row, migrate::MigrateDatabase};
#[cfg(any(feature = "sqlite", feature = "mysql", feature = "postgres"))]
use tauri::Manager;
use tauri::{AppHandle, Runtime};

#[cfg(feature = "mysql")]
use sqlx::MySql;
#[cfg(feature = "postgres")]
use sqlx::Postgres;
#[cfg(feature = "sqlite")]
use sqlx::{Sqlite, pool::PoolOptions, sqlite::SqliteConnection};
#[cfg(feature = "sqlite")]
use std::sync::Arc;
#[cfg(feature = "sqlite")]
use tokio::sync::RwLock;

use crate::LastInsertId;

/// The name of the event emitted for every row change reported by a
/// SQLite update hook.
#[cfg(feature = "sqlite")]
const UPDATE_HOOK_EVENT: &str = "sqlite-update-hook";

/// The payload of the `sqlite-update-hook` event.
#[cfg(feature = "sqlite")]
#[derive(Clone, serde::Serialize)]
struct UpdateHookEvent {
    operation: &'static str,
    database: String,
    table: String,
    rowid: i64,
}

/// A SQLite connection pool that can be rebuilt to install or remove an
/// [update hook](https://sqlite.org/c3ref/update_hook.html).
///
/// SQLite registers update hooks per connection, so installing or removing one
/// replaces the whole pool. The pool is therefore kept behind a lock, which is
/// held for reading while a query runs and for writing while the pool is replaced.
#[cfg(feature = "sqlite")]
pub struct SqlitePoolWithHook {
    pool: Arc<RwLock<Pool<Sqlite>>>,
    db_url: String,
}

#[cfg(feature = "sqlite")]
impl SqlitePoolWithHook {
    /// Returns the lock guarding the current connection pool.
    ///
    /// Read-lock it to run queries. Don't keep a clone of the inner [`Pool`]
    /// around: it is closed when the pool is rebuilt.
    pub fn pool(&self) -> Arc<RwLock<Pool<Sqlite>>> {
        Arc::clone(&self.pool)
    }

    /// Returns the connection string the pool connects with. Unlike the
    /// string the database was loaded with, its path is absolute.
    pub fn db_url(&self) -> &str {
        &self.db_url
    }

    /// Replaces the connection pool with a new one whose connections call
    /// `hook_fn` for every row that is inserted, updated or deleted through
    /// them, or with a pool without an update hook when `hook_fn` is `None`.
    ///
    /// Waits for running queries to finish and closes the previous pool.
    /// `hook_fn` runs on SQLite's worker thread while the statement executes,
    /// so it must not block or use the database.
    pub async fn rebuild_pool<F>(&self, hook_fn: Option<F>) -> Result<(), sqlx::Error>
    where
        F: Fn(sqlx::sqlite::UpdateHookResult) + Send + Sync + 'static,
    {
        let new_pool = if let Some(hook_fn) = hook_fn {
            let hook_fn = Arc::new(hook_fn);
            PoolOptions::new()
                .after_connect(move |conn: &mut SqliteConnection, _meta| {
                    let hook_fn = Arc::clone(&hook_fn);
                    Box::pin(async move {
                        conn.lock_handle().await?.set_update_hook(move |result| {
                            hook_fn(result);
                        });
                        Ok(())
                    })
                })
                .connect(&self.db_url)
                .await?
        } else {
            Pool::connect(&self.db_url).await?
        };

        let mut pool_guard = self.pool.write().await;
        pool_guard.close().await;
        *pool_guard = new_pool;

        Ok(())
    }
}

/// A connection pool for one of the supported database drivers.
///
/// The variant is picked from the scheme of the connection string
/// (`sqlite:`, `mysql:` or `postgres:`) and only the variants whose Cargo
/// feature is enabled exist.
pub enum DbPool {
    /// A SQLite connection pool, wrapped so that an update hook can be
    /// installed on it. Only available with the `sqlite` Cargo feature.
    #[cfg(feature = "sqlite")]
    Sqlite(SqlitePoolWithHook),
    /// A MySQL connection pool. Only available with the `mysql` Cargo feature.
    #[cfg(feature = "mysql")]
    MySql(Pool<MySql>),
    /// A PostgreSQL connection pool. Only available with the `postgres` Cargo feature.
    #[cfg(feature = "postgres")]
    Postgres(Pool<Postgres>),
    /// Placeholder used when none of the `sqlite`, `mysql` and `postgres` Cargo
    /// features is enabled. Connecting always fails and every other operation is a no-op.
    #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
    None,
}

// public methods
/* impl DbPool {
    /// Get the inner Sqlite Pool. Returns None for MySql and Postgres pools.
    #[cfg(feature = "sqlite")]
    pub fn sqlite(&self) -> Option<&Pool<Sqlite>> {
        match self {
            DbPool::Sqlite(pool) => Some(pool),
            _ => None,
        }
    }

    /// Get the inner MySql Pool. Returns None for Sqlite and Postgres pools.
    #[cfg(feature = "mysql")]
    pub fn mysql(&self) -> Option<&Pool<MySql>> {
        match self {
            DbPool::MySql(pool) => Some(pool),
            _ => None,
        }
    }

    /// Get the inner Postgres Pool. Returns None for MySql and Sqlite pools.
    #[cfg(feature = "postgres")]
    pub fn postgres(&self) -> Option<&Pool<Postgres>> {
        match self {
            DbPool::Postgres(pool) => Some(pool),
            _ => None,
        }
    }
} */

// private methods
impl DbPool {
    pub(crate) async fn connect<R: Runtime>(
        conn_url: &str,
        _app: &AppHandle<R>,
        _auto_create: bool,
    ) -> Result<Self, crate::Error> {
        match conn_url
            .split_once(':')
            .ok_or_else(|| crate::Error::InvalidDbUrl(conn_url.to_string()))?
            .0
        {
            #[cfg(feature = "sqlite")]
            "sqlite" => {
                let app_path = _app
                    .path()
                    .app_config_dir()
                    .expect("No App config path was found!");

                if _auto_create {
                    create_dir_all(&app_path).expect("Couldn't create app config dir");
                }

                let db_url = path_mapper(app_path, conn_url);

                ensure_database::<Sqlite>(&db_url, conn_url, _auto_create).await?;
                let pool = Pool::connect(&db_url).await?;
                Ok(Self::Sqlite(SqlitePoolWithHook {
                    pool: Arc::new(RwLock::new(pool)),
                    db_url,
                }))
            }
            #[cfg(feature = "mysql")]
            "mysql" => {
                ensure_database::<MySql>(conn_url, &redact_password(conn_url), _auto_create)
                    .await?;
                Ok(Self::MySql(Pool::connect(conn_url).await?))
            }
            #[cfg(feature = "postgres")]
            "postgres" => {
                ensure_database::<Postgres>(conn_url, &redact_password(conn_url), _auto_create)
                    .await?;
                Ok(Self::Postgres(Pool::connect(conn_url).await?))
            }
            #[cfg(not(any(feature = "sqlite", feature = "postgres", feature = "mysql")))]
            _ => Err(crate::Error::InvalidDbUrl(format!(
                "{conn_url} - No database driver enabled!"
            ))),
            #[cfg(any(feature = "sqlite", feature = "postgres", feature = "mysql"))]
            _ => Err(crate::Error::InvalidDbUrl(conn_url.to_string())),
        }
    }

    pub(crate) async fn migrate(
        &self,
        _migrator: &sqlx::migrate::Migrator,
    ) -> Result<(), crate::Error> {
        match self {
            #[cfg(feature = "sqlite")]
            DbPool::Sqlite(sqlite_pool) => {
                let pool = sqlite_pool.pool.read().await;
                _migrator.run(&*pool).await?
            }
            #[cfg(feature = "mysql")]
            DbPool::MySql(pool) => _migrator.run(pool).await?,
            #[cfg(feature = "postgres")]
            DbPool::Postgres(pool) => _migrator.run(pool).await?,
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => (),
        }
        Ok(())
    }

    pub(crate) async fn close(&self) {
        match self {
            #[cfg(feature = "sqlite")]
            DbPool::Sqlite(sqlite_pool) => sqlite_pool.pool.read().await.close().await,
            #[cfg(feature = "mysql")]
            DbPool::MySql(pool) => pool.close().await,
            #[cfg(feature = "postgres")]
            DbPool::Postgres(pool) => pool.close().await,
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => (),
        }
    }

    /// Starts emitting the `sqlite-update-hook` event for every row that is
    /// inserted, updated or deleted in a SQLite database.
    pub(crate) async fn setup_update_hook<R: Runtime>(
        &self,
        _app: AppHandle<R>,
    ) -> Result<(), crate::Error> {
        match self {
            #[cfg(feature = "sqlite")]
            DbPool::Sqlite(sqlite_pool) => {
                sqlite_pool
                    .rebuild_pool(Some(move |result: sqlx::sqlite::UpdateHookResult| {
                        use sqlx::sqlite::SqliteOperation;
                        use tauri::Emitter;

                        let event = UpdateHookEvent {
                            operation: match result.operation {
                                SqliteOperation::Insert => "INSERT",
                                SqliteOperation::Update => "UPDATE",
                                SqliteOperation::Delete => "DELETE",
                                SqliteOperation::Unknown(_) => "UNKNOWN",
                            },
                            database: result.database.to_string(),
                            table: result.table.to_string(),
                            rowid: result.rowid,
                        };

                        if let Err(e) = _app.emit(UPDATE_HOOK_EVENT, &event) {
                            log::error!("[tauri-plugin-sql] Failed to emit update hook event: {e}");
                        }
                    }))
                    .await?;
                Ok(())
            }
            #[cfg(feature = "mysql")]
            DbPool::MySql(_) => Err(crate::Error::UpdateHookUnsupported),
            #[cfg(feature = "postgres")]
            DbPool::Postgres(_) => Err(crate::Error::UpdateHookUnsupported),
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => Err(crate::Error::UpdateHookUnsupported),
        }
    }

    /// Stops emitting the `sqlite-update-hook` event for a SQLite database.
    pub(crate) async fn remove_update_hook(&self) -> Result<(), crate::Error> {
        match self {
            #[cfg(feature = "sqlite")]
            DbPool::Sqlite(sqlite_pool) => {
                sqlite_pool
                    .rebuild_pool(None::<fn(sqlx::sqlite::UpdateHookResult)>)
                    .await?;
                Ok(())
            }
            #[cfg(feature = "mysql")]
            DbPool::MySql(_) => Err(crate::Error::UpdateHookUnsupported),
            #[cfg(feature = "postgres")]
            DbPool::Postgres(_) => Err(crate::Error::UpdateHookUnsupported),
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => Err(crate::Error::UpdateHookUnsupported),
        }
    }

    pub(crate) async fn execute(
        &self,
        _query: String,
        _values: Vec<JsonValue>,
    ) -> Result<(u64, LastInsertId), crate::Error> {
        Ok(match self {
            #[cfg(feature = "sqlite")]
            DbPool::Sqlite(sqlite_pool) => {
                let pool = sqlite_pool.pool.read().await;
                let mut query = sqlx::query(sqlx::AssertSqlSafe(_query));
                for value in _values {
                    if value.is_null() {
                        query = query.bind(None::<JsonValue>);
                    } else if value.is_string() {
                        query = query.bind(value.as_str().unwrap().to_owned())
                    } else if let Some(number) = value.as_number() {
                        query = query.bind(number.as_f64().unwrap_or_default())
                    } else {
                        query = query.bind(value);
                    }
                }
                let result = pool.execute(query).await?;
                (
                    result.rows_affected(),
                    LastInsertId::Sqlite(result.last_insert_rowid()),
                )
            }
            #[cfg(feature = "mysql")]
            DbPool::MySql(pool) => {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(_query));
                for value in _values {
                    if value.is_null() {
                        query = query.bind(None::<JsonValue>);
                    } else if value.is_string() {
                        query = query.bind(value.as_str().unwrap().to_owned())
                    } else if let Some(number) = value.as_number() {
                        query = query.bind(number.as_f64().unwrap_or_default())
                    } else {
                        query = query.bind(value);
                    }
                }
                let result = pool.execute(query).await?;
                (
                    result.rows_affected(),
                    LastInsertId::MySql(result.last_insert_id()),
                )
            }
            #[cfg(feature = "postgres")]
            DbPool::Postgres(pool) => {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(_query));
                for value in _values {
                    if value.is_null() {
                        query = query.bind(None::<JsonValue>);
                    } else if value.is_string() {
                        query = query.bind(value.as_str().unwrap().to_owned())
                    } else if let Some(number) = value.as_number() {
                        query = query.bind(number.as_f64().unwrap_or_default())
                    } else {
                        query = query.bind(value);
                    }
                }
                let result = pool.execute(query).await?;
                (result.rows_affected(), LastInsertId::Postgres(()))
            }
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => (0, LastInsertId::None),
        })
    }

    pub(crate) async fn select(
        &self,
        _query: String,
        _values: Vec<JsonValue>,
    ) -> Result<Vec<IndexMap<String, JsonValue>>, crate::Error> {
        Ok(match self {
            #[cfg(feature = "sqlite")]
            DbPool::Sqlite(sqlite_pool) => {
                let pool = sqlite_pool.pool.read().await;
                let mut query = sqlx::query(sqlx::AssertSqlSafe(_query));
                for value in _values {
                    if value.is_null() {
                        query = query.bind(None::<JsonValue>);
                    } else if value.is_string() {
                        query = query.bind(value.as_str().unwrap().to_owned())
                    } else if let Some(number) = value.as_number() {
                        query = query.bind(number.as_f64().unwrap_or_default())
                    } else {
                        query = query.bind(value);
                    }
                }
                let rows = pool.fetch_all(query).await?;
                let mut values = Vec::new();
                for row in rows {
                    let mut value = IndexMap::default();
                    for (i, column) in row.columns().iter().enumerate() {
                        let v = row.try_get_raw(i)?;

                        let v = crate::decode::sqlite::to_json(v)?;

                        value.insert(column.name().to_string(), v);
                    }

                    values.push(value);
                }
                values
            }
            #[cfg(feature = "mysql")]
            DbPool::MySql(pool) => {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(_query));
                for value in _values {
                    if value.is_null() {
                        query = query.bind(None::<JsonValue>);
                    } else if value.is_string() {
                        query = query.bind(value.as_str().unwrap().to_owned())
                    } else if let Some(number) = value.as_number() {
                        query = query.bind(number.as_f64().unwrap_or_default())
                    } else {
                        query = query.bind(value);
                    }
                }
                let rows = pool.fetch_all(query).await?;
                let mut values = Vec::new();
                for row in rows {
                    let mut value = IndexMap::default();
                    for (i, column) in row.columns().iter().enumerate() {
                        let v = row.try_get_raw(i)?;

                        let v = crate::decode::mysql::to_json(v)?;

                        value.insert(column.name().to_string(), v);
                    }

                    values.push(value);
                }
                values
            }
            #[cfg(feature = "postgres")]
            DbPool::Postgres(pool) => {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(_query));
                for value in _values {
                    if value.is_null() {
                        query = query.bind(None::<JsonValue>);
                    } else if value.is_string() {
                        query = query.bind(value.as_str().unwrap().to_owned())
                    } else if let Some(number) = value.as_number() {
                        query = query.bind(number.as_f64().unwrap_or_default())
                    } else {
                        query = query.bind(value);
                    }
                }
                let rows = pool.fetch_all(query).await?;
                let mut values = Vec::new();
                for row in rows {
                    let mut value = IndexMap::default();
                    for (i, column) in row.columns().iter().enumerate() {
                        let v = row.try_get_raw(i)?;

                        let v = crate::decode::postgres::to_json(v)?;

                        value.insert(column.name().to_string(), v);
                    }

                    values.push(value);
                }
                values
            }
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => Vec::new(),
        })
    }
}

/// Creates the database if it does not exist yet, or fails with
/// [`crate::Error::DatabaseDoesNotExist`] (naming the connection string `db`
/// the app passed) when `auto_create` is `false`.
/// Errors of the existence check itself (unreachable server, bad credentials)
/// are returned as they are, not as a missing database.
#[cfg(any(feature = "sqlite", feature = "mysql", feature = "postgres"))]
async fn ensure_database<DB: MigrateDatabase>(
    conn_url: &str,
    db: &str,
    auto_create: bool,
) -> Result<(), crate::Error> {
    match DB::database_exists(conn_url).await {
        Ok(true) => Ok(()),
        // When the check fails, creating reports the actual error (or fixes it).
        Ok(false) | Err(_) if auto_create => Ok(DB::create_database(conn_url).await?),
        Ok(false) => Err(crate::Error::DatabaseDoesNotExist(db.to_string())),
        Err(e) => Err(e.into()),
    }
}

/// Removes the password from a `scheme://user:password@host/db` connection string,
/// so it can be put in an error message.
#[cfg(any(feature = "mysql", feature = "postgres"))]
fn redact_password(conn_url: &str) -> String {
    let Some((scheme, rest)) = conn_url.split_once("://") else {
        return conn_url.to_string();
    };
    let authority_end = rest.find(['/', '?']).unwrap_or(rest.len());
    match rest[..authority_end].rsplit_once('@') {
        Some((userinfo, _)) => match userinfo.split_once(':') {
            Some((user, _)) => format!("{scheme}://{user}:***@{}", &rest[userinfo.len() + 1..]),
            None => conn_url.to_string(),
        },
        None => conn_url.to_string(),
    }
}

#[cfg(feature = "sqlite")]
/// Maps the user supplied DB connection string to a connection string
/// with a fully qualified file path to the App's designed "app_path"
fn path_mapper(mut app_path: std::path::PathBuf, connection_string: &str) -> String {
    app_path.push(
        connection_string
            .split_once(':')
            .expect("Couldn't parse the connection string for DB!")
            .1,
    );

    format!(
        "sqlite:{}",
        app_path
            .to_str()
            .expect("Problem creating fully qualified path to Database file!")
    )
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "sqlite")]
    #[test]
    fn ensure_database_respects_auto_create() {
        use super::ensure_database;
        use sqlx::Sqlite;

        let path = std::env::temp_dir().join(format!("tauri-plugin-sql-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let url = format!("sqlite:{}", path.display());

        tauri::async_runtime::block_on(async {
            let err = ensure_database::<Sqlite>(&url, "sqlite:test.db", false)
                .await
                .unwrap_err();
            assert_eq!(err.to_string(), "database sqlite:test.db does not exist");
            assert!(!path.exists());

            ensure_database::<Sqlite>(&url, "sqlite:test.db", true)
                .await
                .unwrap();
            assert!(path.exists());

            ensure_database::<Sqlite>(&url, "sqlite:test.db", false)
                .await
                .unwrap();
        });

        let _ = std::fs::remove_file(&path);
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn update_hook_emits_row_changes_until_removed() {
        use super::{Arc, DbPool, Pool, RwLock, SqlitePoolWithHook, UPDATE_HOOK_EVENT};
        use serde_json::{Value, json};
        use std::sync::Mutex;
        use tauri::Listener;

        let path = std::env::temp_dir().join(format!(
            "tauri-plugin-sql-update-hook-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let db_url = format!("sqlite:{}?mode=rwc", path.display());

        let app = tauri::test::mock_app();
        let events = Arc::new(Mutex::new(Vec::<Value>::new()));
        let events_ = events.clone();
        app.listen(UPDATE_HOOK_EVENT, move |event| {
            let payload = serde_json::from_str(event.payload()).unwrap();
            events_.lock().unwrap().push(payload);
        });

        tauri::async_runtime::block_on(async {
            let db = DbPool::Sqlite(SqlitePoolWithHook {
                pool: Arc::new(RwLock::new(Pool::connect(&db_url).await.unwrap())),
                db_url,
            });
            let run = async |query: &str| {
                db.execute(query.to_string(), Vec::new()).await.unwrap();
            };

            // rows written before the hook is installed are not reported
            run("CREATE TABLE todos (id INTEGER PRIMARY KEY, title TEXT)").await;
            run("INSERT INTO todos (id, title) VALUES (1, 'before')").await;

            db.setup_update_hook(app.handle().clone()).await.unwrap();
            run("INSERT INTO todos (id, title) VALUES (2, 'hooked')").await;
            run("UPDATE todos SET title = 'changed' WHERE id = 2").await;
            run("DELETE FROM todos WHERE id = 1").await;

            let change = |operation: &str, rowid: i64| json!({ "operation": operation, "database": "main", "table": "todos", "rowid": rowid });
            let expected = vec![
                change("INSERT", 2),
                change("UPDATE", 2),
                change("DELETE", 1),
            ];
            assert_eq!(*events.lock().unwrap(), expected);

            // the data written through the previous pools is still there
            let rows = db
                .select("SELECT title FROM todos".into(), Vec::new())
                .await
                .unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["title"], "changed");

            db.remove_update_hook().await.unwrap();
            run("INSERT INTO todos (id, title) VALUES (3, 'unhooked')").await;
            assert_eq!(*events.lock().unwrap(), expected);

            db.close().await;
        });

        let _ = std::fs::remove_file(&path);
    }

    #[cfg(any(feature = "mysql", feature = "postgres"))]
    #[test]
    fn redact_password() {
        use super::redact_password;

        assert_eq!(
            redact_password("mysql://user:secret@localhost:3306/db"),
            "mysql://user:***@localhost:3306/db"
        );
        assert_eq!(
            redact_password("postgres://user:p@ss@host/db?sslmode=require"),
            "postgres://user:***@host/db?sslmode=require"
        );
        assert_eq!(
            redact_password("postgres://user@host/db"),
            "postgres://user@host/db"
        );
        assert_eq!(
            redact_password("postgres://host/db?user=a@b"),
            "postgres://host/db?user=a@b"
        );
    }
}

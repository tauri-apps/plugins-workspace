// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

#[cfg(feature = "sqlite")]
use std::fs::create_dir_all;
use std::sync::Arc;

use indexmap::IndexMap;
use serde_json::Value as JsonValue;
#[cfg(any(feature = "sqlite", feature = "mysql", feature = "postgres"))]
use sqlx::{
    Column, ColumnIndex, Encode, Executor, IntoArguments, Pool, Row, Type, migrate::MigrateDatabase,
};
#[cfg(feature = "sqlite")]
use tauri::Manager;
use tauri::{AppHandle, ResourceId, Runtime};
use tokio::sync::Mutex;

#[cfg(feature = "mysql")]
use sqlx::MySql;
#[cfg(feature = "postgres")]
use sqlx::Postgres;
#[cfg(feature = "sqlite")]
use sqlx::Sqlite;

use crate::{Error, LastInsertId};

/// A connection pool for one of the supported database drivers.
///
/// The variant is picked from the scheme of the connection string
/// (`sqlite:`, `mysql:` or `postgres:`) and only the variants whose Cargo
/// feature is enabled exist.
#[derive(Clone)]
pub enum DbPool {
    /// A SQLite connection pool. Only available with the `sqlite` Cargo feature.
    #[cfg(feature = "sqlite")]
    Sqlite(Pool<Sqlite>),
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

                let db_url = &path_mapper(app_path, conn_url);

                ensure_database::<Sqlite>(db_url, conn_url, _auto_create).await?;
                Ok(Self::Sqlite(Pool::connect(db_url).await?))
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
            DbPool::Sqlite(pool) => _migrator.run(pool).await?,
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
            DbPool::Sqlite(pool) => pool.close().await,
            #[cfg(feature = "mysql")]
            DbPool::MySql(pool) => pool.close().await,
            #[cfg(feature = "postgres")]
            DbPool::Postgres(pool) => pool.close().await,
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => (),
        }
    }

    pub(crate) async fn begin(&self, db: String) -> Result<DbTransaction, crate::Error> {
        let inner = match self {
            #[cfg(feature = "sqlite")]
            DbPool::Sqlite(pool) => DbTransactionInner::Sqlite(pool.begin().await?),
            #[cfg(feature = "mysql")]
            DbPool::MySql(pool) => DbTransactionInner::MySql(pool.begin().await?),
            #[cfg(feature = "postgres")]
            DbPool::Postgres(pool) => DbTransactionInner::Postgres(pool.begin().await?),
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => DbTransactionInner::None,
        };
        Ok(DbTransaction {
            db,
            inner: Mutex::new(Some(inner)),
        })
    }

    pub(crate) async fn execute(
        &self,
        _query: String,
        _values: Vec<JsonValue>,
    ) -> Result<(u64, LastInsertId), crate::Error> {
        match self {
            #[cfg(feature = "sqlite")]
            DbPool::Sqlite(pool) => execute_sqlite(pool, _query, _values).await,
            #[cfg(feature = "mysql")]
            DbPool::MySql(pool) => execute_mysql(pool, _query, _values).await,
            #[cfg(feature = "postgres")]
            DbPool::Postgres(pool) => execute_postgres(pool, _query, _values).await,
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => Ok((0, LastInsertId::None)),
        }
    }

    pub(crate) async fn select(
        &self,
        _query: String,
        _values: Vec<JsonValue>,
    ) -> Result<Vec<IndexMap<String, JsonValue>>, crate::Error> {
        match self {
            #[cfg(feature = "sqlite")]
            DbPool::Sqlite(pool) => {
                select_rows(pool, _query, _values, crate::decode::sqlite::to_json).await
            }
            #[cfg(feature = "mysql")]
            DbPool::MySql(pool) => {
                select_rows(pool, _query, _values, crate::decode::mysql::to_json).await
            }
            #[cfg(feature = "postgres")]
            DbPool::Postgres(pool) => {
                select_rows(pool, _query, _values, crate::decode::postgres::to_json).await
            }
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbPool::None => Ok(Vec::new()),
        }
    }
}

enum DbTransactionInner {
    #[cfg(feature = "sqlite")]
    Sqlite(sqlx::Transaction<'static, Sqlite>),
    #[cfg(feature = "mysql")]
    MySql(sqlx::Transaction<'static, MySql>),
    #[cfg(feature = "postgres")]
    Postgres(sqlx::Transaction<'static, Postgres>),
    #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
    None,
}

/// An active database transaction stored in Tauri's resource table.
pub(crate) struct DbTransaction {
    db: String,
    inner: Mutex<Option<DbTransactionInner>>,
}

impl DbTransaction {
    pub(crate) fn db(&self) -> &str {
        &self.db
    }

    pub(crate) async fn execute(
        &self,
        rid: ResourceId,
        _query: String,
        _values: Vec<JsonValue>,
    ) -> Result<(u64, LastInsertId), crate::Error> {
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or(Error::TransactionNotFound(rid))?;
        match inner {
            #[cfg(feature = "sqlite")]
            DbTransactionInner::Sqlite(tx) => execute_sqlite(&mut **tx, _query, _values).await,
            #[cfg(feature = "mysql")]
            DbTransactionInner::MySql(tx) => execute_mysql(&mut **tx, _query, _values).await,
            #[cfg(feature = "postgres")]
            DbTransactionInner::Postgres(tx) => execute_postgres(&mut **tx, _query, _values).await,
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbTransactionInner::None => Ok((0, LastInsertId::None)),
        }
    }

    pub(crate) async fn select(
        &self,
        rid: ResourceId,
        _query: String,
        _values: Vec<JsonValue>,
    ) -> Result<Vec<IndexMap<String, JsonValue>>, crate::Error> {
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or(Error::TransactionNotFound(rid))?;
        match inner {
            #[cfg(feature = "sqlite")]
            DbTransactionInner::Sqlite(tx) => {
                select_rows(&mut **tx, _query, _values, crate::decode::sqlite::to_json).await
            }
            #[cfg(feature = "mysql")]
            DbTransactionInner::MySql(tx) => {
                select_rows(&mut **tx, _query, _values, crate::decode::mysql::to_json).await
            }
            #[cfg(feature = "postgres")]
            DbTransactionInner::Postgres(tx) => {
                select_rows(&mut **tx, _query, _values, crate::decode::postgres::to_json).await
            }
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbTransactionInner::None => Ok(Vec::new()),
        }
    }

    pub(crate) async fn commit(&self, rid: ResourceId) -> Result<(), crate::Error> {
        let inner = self
            .inner
            .lock()
            .await
            .take()
            .ok_or(Error::TransactionNotFound(rid))?;
        match inner {
            #[cfg(feature = "sqlite")]
            DbTransactionInner::Sqlite(tx) => tx.commit().await?,
            #[cfg(feature = "mysql")]
            DbTransactionInner::MySql(tx) => tx.commit().await?,
            #[cfg(feature = "postgres")]
            DbTransactionInner::Postgres(tx) => tx.commit().await?,
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbTransactionInner::None => (),
        }
        Ok(())
    }

    pub(crate) async fn rollback(&self, rid: ResourceId) -> Result<(), crate::Error> {
        let inner = self
            .inner
            .lock()
            .await
            .take()
            .ok_or(Error::TransactionNotFound(rid))?;
        match inner {
            #[cfg(feature = "sqlite")]
            DbTransactionInner::Sqlite(tx) => tx.rollback().await?,
            #[cfg(feature = "mysql")]
            DbTransactionInner::MySql(tx) => tx.rollback().await?,
            #[cfg(feature = "postgres")]
            DbTransactionInner::Postgres(tx) => tx.rollback().await?,
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbTransactionInner::None => (),
        }
        Ok(())
    }

    pub(crate) async fn abort(&self) {
        let Some(inner) = self.inner.lock().await.take() else {
            return;
        };
        match inner {
            #[cfg(feature = "sqlite")]
            DbTransactionInner::Sqlite(tx) => {
                let _ = tx.rollback().await;
            }
            #[cfg(feature = "mysql")]
            DbTransactionInner::MySql(tx) => {
                let _ = tx.rollback().await;
            }
            #[cfg(feature = "postgres")]
            DbTransactionInner::Postgres(tx) => {
                let _ = tx.rollback().await;
            }
            #[cfg(not(any(feature = "sqlite", feature = "mysql", feature = "postgres")))]
            DbTransactionInner::None => (),
        }
    }
}

impl tauri::Resource for DbTransaction {
    fn close(self: Arc<Self>) {
        // Dropping `sqlx::Transaction` queues a rollback on the connection and
        // returns it to the pool without needing to block here.
        if let Ok(mut guard) = self.inner.try_lock() {
            guard.take();
        }
    }
}

#[cfg(any(feature = "sqlite", feature = "mysql", feature = "postgres"))]
fn build_query<DB: sqlx::Database>(
    query_str: String,
    values: Vec<JsonValue>,
) -> sqlx::query::Query<'static, DB, DB::Arguments>
where
    Option<JsonValue>: Encode<'static, DB> + Type<DB>,
    String: Encode<'static, DB> + Type<DB>,
    f64: Encode<'static, DB> + Type<DB>,
    JsonValue: Encode<'static, DB> + Type<DB>,
{
    let mut query = sqlx::query(sqlx::AssertSqlSafe(query_str));
    for value in values {
        if value.is_null() {
            query = query.bind(None::<JsonValue>);
        } else if value.is_string() {
            query = query.bind(value.as_str().unwrap().to_owned());
        } else if let Some(number) = value.as_number() {
            query = query.bind(number.as_f64().unwrap_or_default());
        } else {
            query = query.bind(value);
        }
    }
    query
}

#[cfg(feature = "sqlite")]
async fn execute_sqlite<'e, E>(
    executor: E,
    query: String,
    values: Vec<JsonValue>,
) -> Result<(u64, LastInsertId), crate::Error>
where
    E: Executor<'e, Database = Sqlite>,
{
    let query = build_query::<Sqlite>(query, values);
    let result = executor.execute(query).await?;
    Ok((
        result.rows_affected(),
        LastInsertId::Sqlite(result.last_insert_rowid()),
    ))
}

#[cfg(feature = "mysql")]
async fn execute_mysql<'e, E>(
    executor: E,
    query: String,
    values: Vec<JsonValue>,
) -> Result<(u64, LastInsertId), crate::Error>
where
    E: Executor<'e, Database = MySql>,
{
    let query = build_query::<MySql>(query, values);
    let result = executor.execute(query).await?;
    Ok((
        result.rows_affected(),
        LastInsertId::MySql(result.last_insert_id()),
    ))
}

#[cfg(feature = "postgres")]
async fn execute_postgres<'e, E>(
    executor: E,
    query: String,
    values: Vec<JsonValue>,
) -> Result<(u64, LastInsertId), crate::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    let query = build_query::<Postgres>(query, values);
    let result = executor.execute(query).await?;
    Ok((result.rows_affected(), LastInsertId::Postgres(())))
}

#[cfg(any(feature = "sqlite", feature = "mysql", feature = "postgres"))]
async fn select_rows<'e, DB, E, F>(
    executor: E,
    query: String,
    values: Vec<JsonValue>,
    decode: F,
) -> Result<Vec<IndexMap<String, JsonValue>>, crate::Error>
where
    DB: sqlx::Database,
    E: Executor<'e, Database = DB>,
    F: for<'r> Fn(DB::ValueRef<'r>) -> Result<JsonValue, crate::Error>,
    Option<JsonValue>: Encode<'static, DB> + Type<DB>,
    String: Encode<'static, DB> + Type<DB>,
    f64: Encode<'static, DB> + Type<DB>,
    JsonValue: Encode<'static, DB> + Type<DB>,
    DB::Arguments: IntoArguments<DB>,
    usize: ColumnIndex<DB::Row>,
{
    let query = build_query::<DB>(query, values);
    let rows = executor.fetch_all(query).await?;
    let mut values = Vec::new();
    for row in rows {
        let mut value = IndexMap::default();
        for (i, column) in row.columns().iter().enumerate() {
            let v = row.try_get_raw(i)?;
            let v = decode(v)?;
            value.insert(column.name().to_string(), v);
        }
        values.push(value);
    }
    Ok(values)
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
    fn with_sqlite_pool<F, Fut>(name: &str, f: F)
    where
        F: FnOnce(super::DbPool, String) -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        use super::{DbPool, ensure_database};
        use sqlx::{Pool, Sqlite};

        let path =
            std::env::temp_dir().join(format!("tauri-plugin-sql-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let url = format!("sqlite:{}", path.display());

        tauri::async_runtime::block_on(async {
            ensure_database::<Sqlite>(&url, &url, true).await.unwrap();
            let pool = DbPool::Sqlite(Pool::connect(&url).await.unwrap());
            pool.execute(
                "CREATE TABLE items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"
                    .to_string(),
                Vec::new(),
            )
            .await
            .unwrap();

            f(pool.clone(), url.clone()).await;
            pool.close().await;
        });

        let _ = std::fs::remove_file(&path);
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn transaction_commit_persists_changes() {
        with_sqlite_pool("tx-commit", |pool, url| async move {
            let tx = pool.begin(url).await.unwrap();
            tx.execute(
                1,
                "INSERT INTO items (name) VALUES ($1)".to_string(),
                vec![serde_json::json!("alpha")],
            )
            .await
            .unwrap();
            tx.execute(
                1,
                "INSERT INTO items (name) VALUES ($1)".to_string(),
                vec![serde_json::json!("beta")],
            )
            .await
            .unwrap();

            let in_tx = tx
                .select(
                    1,
                    "SELECT name FROM items ORDER BY id".to_string(),
                    Vec::new(),
                )
                .await
                .unwrap();
            assert_eq!(in_tx.len(), 2);

            tx.commit(1).await.unwrap();

            let rows = pool
                .select("SELECT name FROM items ORDER BY id".to_string(), Vec::new())
                .await
                .unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0]["name"], serde_json::json!("alpha"));
            assert_eq!(rows[1]["name"], serde_json::json!("beta"));
        });
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn transaction_rollback_reverts_changes() {
        with_sqlite_pool("tx-rollback", |pool, url| async move {
            pool.execute(
                "INSERT INTO items (name) VALUES ($1)".to_string(),
                vec![serde_json::json!("initial")],
            )
            .await
            .unwrap();

            let tx = pool.begin(url).await.unwrap();
            tx.execute(1, "DELETE FROM items".to_string(), Vec::new())
                .await
                .unwrap();
            tx.execute(
                1,
                "INSERT INTO items (name) VALUES ($1)".to_string(),
                vec![serde_json::json!("uncommitted")],
            )
            .await
            .unwrap();

            tx.rollback(1).await.unwrap();

            let rows = pool
                .select("SELECT name FROM items ORDER BY id".to_string(), Vec::new())
                .await
                .unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["name"], serde_json::json!("initial"));
        });
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn transaction_drop_rolls_back_and_releases_write_lock() {
        use tauri::ResourceTable;

        with_sqlite_pool("tx-drop", |pool, url| async move {
            let tx = pool.begin(url).await.unwrap();
            tx.execute(
                1,
                "INSERT INTO items (name) VALUES ($1)".to_string(),
                vec![serde_json::json!("dropped")],
            )
            .await
            .unwrap();

            let mut table = ResourceTable::default();
            let rid = table.add(tx);
            table.close(rid).unwrap();

            // Subsequent pool write must succeed without SQLITE_BUSY.
            pool.execute(
                "INSERT INTO items (name) VALUES ($1)".to_string(),
                vec![serde_json::json!("after-drop")],
            )
            .await
            .unwrap();

            let rows = pool
                .select("SELECT name FROM items ORDER BY id".to_string(), Vec::new())
                .await
                .unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["name"], serde_json::json!("after-drop"));
        });
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn transaction_cannot_be_reused_after_commit_or_rollback() {
        with_sqlite_pool("tx-reuse", |pool, url| async move {
            let committed = pool.begin(url.clone()).await.unwrap();
            committed.commit(42).await.unwrap();

            assert!(matches!(
                committed
                    .execute(42, "SELECT 1".to_string(), Vec::new())
                    .await,
                Err(crate::Error::TransactionNotFound(42))
            ));
            assert!(matches!(
                committed
                    .select(42, "SELECT 1".to_string(), Vec::new())
                    .await,
                Err(crate::Error::TransactionNotFound(42))
            ));
            assert!(matches!(
                committed.commit(42).await,
                Err(crate::Error::TransactionNotFound(42))
            ));
            assert!(matches!(
                committed.rollback(42).await,
                Err(crate::Error::TransactionNotFound(42))
            ));

            let rolled_back = pool.begin(url).await.unwrap();
            rolled_back.rollback(99).await.unwrap();
            assert!(matches!(
                rolled_back
                    .execute(99, "SELECT 1".to_string(), Vec::new())
                    .await,
                Err(crate::Error::TransactionNotFound(99))
            ));
        });
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn pool_close_succeeds_after_aborting_active_transaction() {
        use super::{DbPool, ensure_database};
        use sqlx::{Pool, Sqlite};
        use std::{sync::mpsc, time::Duration};

        let path = std::env::temp_dir().join(format!(
            "tauri-plugin-sql-tx-abort-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let url = format!("sqlite:{}", path.display());

        tauri::async_runtime::block_on(async {
            ensure_database::<Sqlite>(&url, &url, true).await.unwrap();
            let pool = DbPool::Sqlite(Pool::connect(&url).await.unwrap());
            pool.execute(
                "CREATE TABLE items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"
                    .to_string(),
                Vec::new(),
            )
            .await
            .unwrap();

            let tx = pool.begin(url.clone()).await.unwrap();
            tx.execute(
                1,
                "INSERT INTO items (name) VALUES ($1)".to_string(),
                vec![serde_json::json!("aborted")],
            )
            .await
            .unwrap();

            tx.abort().await;

            let (done_tx, done_rx) = mpsc::channel();
            let pool_to_close = pool.clone();
            tauri::async_runtime::spawn(async move {
                pool_to_close.close().await;
                let _ = done_tx.send(());
            });
            done_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("pool.close() deadlocked after aborting transaction");

            let reopened = DbPool::Sqlite(Pool::connect(&url).await.unwrap());
            let rows = reopened
                .select("SELECT name FROM items".to_string(), Vec::new())
                .await
                .unwrap();
            assert!(rows.is_empty());
            reopened.close().await;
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

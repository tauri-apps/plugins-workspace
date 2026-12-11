---
sql: minor
sql-js: minor
---

Added `Database.setupUpdateHook` and `Database.removeUpdateHook` for SQLite databases. While the hook is installed, the `sqlite-update-hook` event is emitted for every inserted, updated or deleted row. The commands need the new `sql:allow-setup-update-hook` and `sql:allow-remove-update-hook` permissions, which are not part of the default set.

In Rust, `DbPool::Sqlite` now holds a `SqlitePoolWithHook` instead of a `Pool<Sqlite>`. Code that matches on it gets the pool from `SqlitePoolWithHook::pool`.

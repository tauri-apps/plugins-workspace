---
sql: minor
sql-js: minor
---

Add transaction support via `Database.beginTransaction()` and `Database.transaction()`, backed by `sqlx::Transaction` handles stored in Tauri's `ResourceTable` with automatic rollback on drop, page reload, window close, or database close.

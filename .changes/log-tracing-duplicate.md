---
log: patch
log-js: patch
---

With the `tracing` feature, each webview log now reaches a `tracing` subscriber or a `log` -> `tracing` bridge only once instead of twice.

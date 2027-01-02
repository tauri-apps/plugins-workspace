---
log: patch
log-js: patch
---

Fixed log file names that contain a dot being cut at the last dot, e.g. `My App 1.0` now logs to `My App 1.0.log` instead of `My App 1.log`. The old file is not moved or removed.

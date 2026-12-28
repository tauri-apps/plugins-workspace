---
clipboard-manager: minor
clipboard-manager-js: minor
---

Added `readFiles` (`Clipboard::read_files` in Rust) to get the paths of files copied to the clipboard, for example from a file manager. It requires the `clipboard-manager:allow-read-files` permission and is only supported on desktop.

---
updater: patch
updater-js: patch
---

Fixed macOS update installation freezing the app's windows while the administrator password prompt is open. The AppleScript now runs via `/usr/bin/osascript` as a child process on the calling thread instead of on the main thread.

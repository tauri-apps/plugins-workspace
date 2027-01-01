---
autostart: minor
autostart-js: minor
---

Added `MacosLauncher::SMAppService` to register the app as a macOS login item through the `SMAppService` API (macOS 13+). The app shows up under System Settings > General > Login Items. It should run from a code-signed `.app` bundle, and launch arguments are not passed in this mode. On macOS versions older than 13 the plugin falls back to `MacosLauncher::LaunchAgent`. A Launch Agent plist left over from that fallback or from an older app version counts as enabled, and `enable` and `disable` remove it.

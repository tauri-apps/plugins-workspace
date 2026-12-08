---
notification: minor
notification-js: minor
---

On macOS, `isPermissionGranted()` and `requestPermission()` now use the real `UNUserNotificationCenter` authorization state instead of always reporting `granted`:

- `isPermissionGranted()` returns `false` once the user disables the app in System Settings → Notifications;
- `requestPermission()` shows the system authorization prompt the first time it is called.

The legacy behavior is kept for unbundled `tauri dev` binaries, where `UNUserNotificationCenter` cannot be used.

---
notification: patch
---

Map `sound: "default"` on iOS to `UNNotificationSound.default` so callers can request the system default notification sound without bundling a custom audio file.

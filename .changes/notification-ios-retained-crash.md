---
notification: patch
---

Avoid force-unwrapping `notificationsMap` on iOS when converting retained notifications in `toActiveNotification`, add thread-safe bounded cache eviction (256 entries), and prune cached entries on `cancel` and `removeActive`.

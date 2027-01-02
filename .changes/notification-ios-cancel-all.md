---
notification: patch
notification-js: patch
---

Fix `Notification::cancel_all` doing nothing on iOS. It sent null arguments, which the iOS plugin could not parse, so pending notifications were never removed. It now sends an empty object, the same as the JavaScript `cancelAll` function.

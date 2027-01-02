---
notification: patch
notification-js: patch
---

Fixed `pending()` on iOS not returning the `schedule` of the notifications, which made the Rust API fail whenever a notification was scheduled. Notifications without a schedule are no longer listed, the same as on Android.

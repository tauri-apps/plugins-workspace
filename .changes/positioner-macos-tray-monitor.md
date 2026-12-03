---
positioner: patch
positioner-js: patch
---

Fixed the `Tray*` positions on macOS with monitors of different scale factors. The window now lands next to the tray icon on the tray's monitor instead of on another monitor, and `moveWindowConstrained` keeps it inside the tray's monitor.

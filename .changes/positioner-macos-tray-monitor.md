---
positioner: patch
positioner-js: patch
---

Fixed the `Tray*` positions on macOS with monitors of different scale factors, which could put the window on the wrong monitor or off screen. `moveWindowConstrained` now also keeps the window inside the tray's monitor in that setup.

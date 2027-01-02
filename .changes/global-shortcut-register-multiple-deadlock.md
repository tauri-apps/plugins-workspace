---
global-shortcut: patch
global-shortcut-js: patch
---

Fix a deadlock on Linux X11 when a registered shortcut is pressed while `register_multiple`, `on_shortcuts` or the JS `register` function is registering shortcuts. The shortcuts lock is no longer held during the blocking register call.

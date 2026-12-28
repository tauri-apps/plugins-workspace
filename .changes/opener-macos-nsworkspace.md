---
opener: patch
opener-js: patch
---

Use `NSWorkspace.sharedWorkspace.openURL:` directly when opening URLs with the default handler on macOS instead of spawning `/usr/bin/open`, preserving the calling app's sender PID and bundle ID for macOS URL routers (such as Finicky, Velja, and Choosy).

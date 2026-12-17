---
"single-instance": patch
---

On Windows, the callback now runs on a background thread, as it already does on Linux and macOS, instead of inside the window procedure that receives the second instance's arguments. Creating a window from the callback no longer deadlocks the app.

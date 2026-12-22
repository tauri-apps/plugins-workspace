---
"single-instance": patch
---

On Windows, the single-instance plugin uses a message-only window, so its internal `<identifier>-siw` window stays out of screen sharing pickers and top-level window enumerations.

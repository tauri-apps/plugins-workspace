---
"single-instance": patch
---

On Windows, the internal window no longer has the `WS_VISIBLE` style, so it doesn't show up as an empty `<identifier>-siw` entry in screen sharing pickers or window enumerations.

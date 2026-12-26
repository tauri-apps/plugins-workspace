---
"store": patch
"store-js": patch
---

Store files are now saved to a temporary file first and then renamed over the old one, so a crash or a power loss during a save no longer leaves an empty or zeroed store file. The file's permissions are kept.

---
"fs": patch
"fs-js": patch
---

Run `create`, `open`, `mkdir`, `remove`, `rename`, `stat`, `lstat`, `fstat`, `exists`, `read_text_file_lines` and `watch` as async commands, so they no longer run on the main thread. A path that is slow to answer, such as a file on an offline network share, no longer freezes the window.

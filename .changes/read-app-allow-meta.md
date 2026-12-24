---
fs: minor
fs-js: minor
---

Changed `fs:default` to include `allow-app-read-recursive` instead of `read-app-specific-dirs-recursive`, which now includes the following additional permissions:

- `stat`
- `lstat`
- `fstat`
- `size`

and

- `open`
- `read`
- `seek`
- `watch`

Deprecated `read-app-specific-dirs-recursive`.

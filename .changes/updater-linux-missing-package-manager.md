---
updater: patch
updater-js: patch
---

On Linux, installing a `.deb` or `.rpm` update now returns a `PackageManagerNotFound` error when `dpkg` or `rpm` is not installed, instead of asking the user for their password first.

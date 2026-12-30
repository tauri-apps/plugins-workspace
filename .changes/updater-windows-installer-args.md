---
"updater": minor
"updater-js": minor
---

Added `nsisInstallerArgs` and `msiInstallerArgs` under `plugins.updater.windows` to pass arguments only to the matching installer. Existing `installerArgs` still apply to both. Move NSIS-only flags such as `/NS` to `nsisInstallerArgs` when distributing both formats. Arguments added with the plugin `Builder` now also apply when `windows` is omitted.

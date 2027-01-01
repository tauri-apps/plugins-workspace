---
"store": minor
"store-js": minor
---

A store whose file exists but couldn't be read or parsed (for example after a permission change or a partial write) no longer overwrites that file. Saving it, including the auto save and the save on exit, fails with the new `Error::LoadFailed` until a `reload` succeeds, and the load error is logged as a warning. A missing store file still starts a new store. To start over from a broken file on purpose, build the store with `StoreBuilder::create_new`.

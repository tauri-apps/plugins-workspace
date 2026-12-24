---
shell: patch
shell-js: patch
---

Fix `sidecar()` not finding external binaries in `cargo test` with Cargo's new build-dir layout (the default since Rust 1.100), where test executables are built in `target/<profile>/build/<pkg>/<hash>/` instead of `target/<profile>/deps/`.

---
barcode-scanner: patch
barcode-scanner-js: patch
---

Fixed a crash on Android when opening the scanner in release builds, caused by R8 stripping the constructors of the ML Kit registrars. Added ProGuard rules to keep them.

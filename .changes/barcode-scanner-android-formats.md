---
barcode-scanner: patch
barcode-scanner-js: patch
---

On Android, `scan()` no longer always adds the QR code format: only the formats passed in `formats` are scanned.

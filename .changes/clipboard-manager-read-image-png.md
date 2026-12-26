---
"clipboard-manager": minor
"clipboard-manager-js": minor
---

Added `readImagePng` (Rust: `Clipboard::read_image_png`, command `read_image_png`) to read the clipboard image encoded as PNG, avoiding the large RGBA buffer transferred by `readImage`.

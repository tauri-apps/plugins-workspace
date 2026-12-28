---
"geolocation": minor
"geolocation-js": minor
---

Added support for Windows. The commands no longer resolve to placeholders there, but read the location from Windows' location service. Set `enableHighAccuracy` to use a GPS receiver if the device has one.

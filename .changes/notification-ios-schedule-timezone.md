---
"notification": patch
"notification-js": patch
---

Fix `Schedule::At` / `Schedule.at` dates being read in the device's time zone instead of UTC on iOS, and dates with a UTC offset other than `Z` being rejected. Apps that shifted the date by the UTC offset to work around this must remove that adjustment.

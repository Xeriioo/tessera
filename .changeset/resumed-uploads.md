---
"tessera-server": patch
---

On local storage, a request its sender had given up on could cut the file back after the upload had been carried on, and the finished file was damaged. Such a request is now refused.

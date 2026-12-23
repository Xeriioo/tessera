---
"tessera-server": minor
"web": minor
---

Code is recognised and shown properly, whether it is pasted or sent as a file. The site and `tess` read the same list of 45 languages and go by the file's name, then its `#!` line, then what it contains. The Code tab shows the language it found as you type and lets you pick another, and a source file dropped or pasted there fills in the text and the name.

On the share page, a source file opens in the same view as a snippet, alone or among several files. It has line numbers, a link to a line or a range (click a number, then Shift-click another), copy, line wrapping and a download. Markdown can be read laid out or as source, without running HTML or loading images from elsewhere, and a diff shows what was added and removed. Files up to 1 MB are shown; larger ones are downloaded. Opening a share that holds a single source file now counts as one retrieval, as it already did for a picture or a PDF.

`tess send` gives notes from a pipe the right language, and `--language` sends a source file as a snippet or overrides the guess. `tess get` prints a snippet in colour on a terminal and leaves it untouched in a pipe. In the full-screen view, the language follows what is written until you pick one.

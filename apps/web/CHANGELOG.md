# web

## 2.1.1

No changes in this release.

## 2.1.0

### Minor Changes

- [#29](https://github.com/Xeriioo/tessera/pull/29) [`7358311`](https://github.com/Xeriioo/tessera/commit/7358311a2a22a48ca689b718a0ea699c9f79d50f) Thanks [@Xeriioo](https://github.com/Xeriioo)! - Pages show up sooner, by 0.2 to 0.3 seconds on a slow phone. A page's own code is asked for at once instead of after the previous file, the text font comes with the page, and scripts and styles are compressed once, when the site is built, so they are smaller and cost the server nothing to send.

## 2.0.1

### Patch Changes

- [#27](https://github.com/Xeriioo/tessera/pull/27) [`5b9eb23`](https://github.com/Xeriioo/tessera/commit/5b9eb2341e9d70b536b14947db521fac56a9df50) Thanks [@Xeriioo](https://github.com/Xeriioo)! - An instance with no description of its own is introduced in its language, English or French. Search engines and chat apps were still given a Chinese one.

## 2.0.0

### Major Changes

- [`3cbd605`](https://github.com/Xeriioo/tessera/commit/3cbd605e8ac75d5e704a951ac89b70ecf83d732c) Thanks [@Xeriioo](https://github.com/Xeriioo)! - The whole site has a new look: neutral greys, the Geist typeface and panels in two layers, what you share on top and what goes with it below. Files are dropped on a surface that gives way under them, then listed underneath, each with its own progress, and an upload can be cancelled, or tried again when it fails. Every kind of file has its icon, on the upload page, the share page and in My shares. The result shows the QR code, then the code to read aloud, the link and its settings. My shares shows how long each share has left.
  
  The default accent is now `ink`, the text colour. The seven colours, orange included, are still there to pick in the appearance settings. The coloured background shapes, glass effects and glows are gone, and codes longer than eight characters fit small phones.

### Minor Changes

- [#19](https://github.com/Xeriioo/tessera/pull/19) [`66e353d`](https://github.com/Xeriioo/tessera/commit/66e353d0838bfcf09cfcdc193b0d840bcc10d98a) Thanks [@Xeriioo](https://github.com/Xeriioo)! - Code is recognised and shown properly, whether it is pasted or sent as a file. The site and `tess` read the same list of 45 languages and go by the file's name, then its `#!` line, then what it contains. The Code tab shows the language it found as you type and lets you pick another, and a source file dropped or pasted there fills in the text and the name.
  
  On the share page, a source file opens in the same view as a snippet, alone or among several files. It has line numbers, a link to a line or a range (click a number, then Shift-click another), copy, line wrapping and a download. Markdown can be read laid out or as source, without running HTML or loading images from elsewhere, and a diff shows what was added and removed. Files up to 1 MB are shown; larger ones are downloaded. Opening a share that holds a single source file now counts as one retrieval, as it already did for a picture or a PDF.
  
  `tess send` gives notes from a pipe the right language, and `--language` sends a source file as a snippet or overrides the guess. `tess get` prints a snippet in colour on a terminal and leaves it untouched in a pipe. In the full-screen view, the language follows what is written until you pick one.

- [`fc6d531`](https://github.com/Xeriioo/tessera/commit/fc6d5319a162d7458573a8b8ba2e1a0676b33faa) Thanks [@Xeriioo](https://github.com/Xeriioo)! - The interface and link previews are now in English or French, replacing Japanese and both Chinese variants. Everyone starts in the instance's default language, whatever their browser asks for, and picks the other from the language menu.

- [`aa38f2b`](https://github.com/Xeriioo/tessera/commit/aa38f2b44d5d2233d3349f9b7024f7547fb1d17b) Thanks [@Xeriioo](https://github.com/Xeriioo)! - The picture chat apps show for a share link has the site's new look: the share page's panel in its dark colours, with the icon for the kind of file, the name large enough to read on a phone, and code in the colours the page gives it. It is set in Geist, with the previous fonts still there for what Geist does not cover. What a card reveals has not changed. A layout you wrote yourself is kept as it is, except that one naming no font is now set in Geist instead of DejaVu Sans.

- [`3240499`](https://github.com/Xeriioo/tessera/commit/324049914b79c9db5f62ce2d30f245e27e1145d4) Thanks [@Xeriioo](https://github.com/Xeriioo)! - The upload and share pages move. Files land on a surface of dots that swells, follows the pointer, gives way under what is dragged and fills up as it is sent, and the icon on it turns into the kind of file held over it, then into the percentage. On the share page a preview comes up through the dots, and pressing Download sends them into the button. With reduced motion everything stays still.
  
  Behind them, a sea of dots rolls along the bottom of the page. It roughens while files are held or sent and carries a wave when they land or are downloaded, and it stays clear of any text.
  
  Files can be dropped anywhere on the upload page or pasted, screenshots included, and an upload shows its speed and the time left.

- [`b8beda9`](https://github.com/Xeriioo/tessera/commit/b8beda902ea9d873757a8424e59578f26dc7a793) Thanks [@Xeriioo](https://github.com/Xeriioo)! - An account gets a mail when files arrive through one of its request links, with the sender, the file names and a button to the page they are on. One mail per delivery, once every file is in, and only to a confirmed address. An administrator can turn it off in the Email settings (`mail.deposit_notices`).
  
  Every mail the server sends is now laid out like the site, in light and dark, and written in the instance's language. The plain text version is still there, the link is always shown in full, and nothing is loaded when a mail is opened.

- [#18](https://github.com/Xeriioo/tessera/pull/18) [`bbdb7f2`](https://github.com/Xeriioo/tessera/commit/bbdb7f283799482ccdcfd0f55c4d7b4a1fea0992) Thanks [@Xeriioo](https://github.com/Xeriioo)! - Send a share or a request by mail from the site. Type one or more addresses under the link and each person gets a link of their own, so the list below says who opened it, who downloaded it or sent files, and which address didn't work. Anyone still expected gets one reminder, the day before the link ends. It needs a mail relay and a confirmed address, and an administrator can turn it off in the mail settings.
  
  From a terminal, `tess send --mail name@example.com` and `tess request new --mail` do the same.

- [#18](https://github.com/Xeriioo/tessera/pull/18) [`bbdb7f2`](https://github.com/Xeriioo/tessera/commit/bbdb7f283799482ccdcfd0f55c4d7b4a1fea0992) Thanks [@Xeriioo](https://github.com/Xeriioo)! - A request can list what it expects, such as an ID and a proof of address, and limit the file types it takes. Whoever answers gets one line per item, and files dropped on the page find their line by name. On the received files page the list is ticked as things arrive. In `tess`, `request new` takes `--item` and `--accept`, and `send --to` takes `--as`.
  
  Answering a request with several large files works again: the second one used to be refused.

- [`761eefb`](https://github.com/Xeriioo/tessera/commit/761eefb08d704d73b7efe541a901bb692715ec87) Thanks [@Xeriioo](https://github.com/Xeriioo)! - Ask for files instead of sending them. The new Receive tab makes a link with a title, a message, an end date and, if wanted, a password and a size limit. Whoever opens it drops their files there without an account and can leave their name. What arrives stays private to you until you open it to others.
  
  Received files have a page of their own, apart from My shares. Each link lists what came through it, with who sent it, when, and what has not been opened yet, and can be copied, closed or deleted from there. A dot on the account menu says something new arrived. `GET /api/v1/shares` takes `received` and `request` for the same split, and a request reports its `unopened_count`.

- [#25](https://github.com/Xeriioo/tessera/pull/25) [`783b31d`](https://github.com/Xeriioo/tessera/commit/783b31d351e4a52f09f40e60c6d150e4257972e4) Thanks [@Xeriioo](https://github.com/Xeriioo)! - A file share can ask for an opinion. Whoever has the link comments on it, on a point of an image or a PDF page if need be, then approves it or asks for a change. The owner answers and settles comments, sees where each share stands in My shares, and is told by mail and by webhook (`share.commented`, `share.reviewed`).

- [`3f0876c`](https://github.com/Xeriioo/tessera/commit/3f0876c7ecf10db66541fec22529736289f90ce1) Thanks [@Xeriioo](https://github.com/Xeriioo)! - Several photos open as a gallery. A share of more than one file shows its photos and videos as a mosaic, and one tap opens any of them full screen: swipe or use the arrows to move, pinch to zoom, pull down to close. On a phone a photo saves straight to the photo library. Thumbnails are made in the sender's browser, so the mosaic is light even when the photos are not, and opening everything still counts as one retrieval. End-to-end encrypted shares keep the plain list.
  
  PDFs can be read on the share page, page by page, without downloading them first.

- [`16c4bbc`](https://github.com/Xeriioo/tessera/commit/16c4bbc17f39a480e232a00488e5fff563639268) Thanks [@Xeriioo](https://github.com/Xeriioo)! - The page a share link opens has been redesigned. What was shared sits on a ticket, with the download button always in reach on the stub below it: photos, videos and audio fill the top, other files get a drawn sheet, several files are listed with their sizes, and plain notes read as text rather than code. Text shares offer Copy first. The expiry is relative ("in 7 days"), a retrieval limit shows only when there is one, and the button says when the download has started. Downloads themselves work as before.

- [`3b9597f`](https://github.com/Xeriioo/tessera/commit/3b9597f67eea4dc1d2d4b3ce4b8fbdf6ab2f7eeb) Thanks [@Xeriioo](https://github.com/Xeriioo)! - Signing in now looks like the rest of the site. The sign-in page and everything around it (creating an account, a forgotten or new password, two-step codes, confirming an email, allowing a device, entering a share code) sit on the same panel over the sea of dots, with an icon in dots that changes from one step to the next.
  
  Where one sign-in provider is set up, it is the main button and comes before the password. When sign-ups are closed too, the password form stays behind "Use a password". A provider sign-in that failed says why at the top of the panel.

- [#24](https://github.com/Xeriioo/tessera/pull/24) [`69a3ca5`](https://github.com/Xeriioo/tessera/commit/69a3ca5bd51220637ab2c37336bb810c7dd4368a) Thanks [@Xeriioo](https://github.com/Xeriioo)! - A file share can be kept as a space: no end date, and one link behind which its owner adds, replaces and removes files. Any file share can also be opened to its visitors, who then add their own files under their name, for an album everybody fills. From the command line, `tess send --space` and `--album` make them, and `tess add` adds or replaces files.

- [`0de9e71`](https://github.com/Xeriioo/tessera/commit/0de9e71547aea0722997aa29b6ce9c729d065b50) Thanks [@Xeriioo](https://github.com/Xeriioo)! - A share can carry a title and a short message. Both are typed on the finished upload, or later from Manage, exactly where the recipient reads them, and save themselves. A share with a password can also have a readable link such as `/s/holidays`; the code keeps working beside it.

### Patch Changes

- [`329b057`](https://github.com/Xeriioo/tessera/commit/329b057f52673ab55ddef6b5f1bda7c9f7da3c6a) Thanks [@Xeriioo](https://github.com/Xeriioo)! - When anonymous uploads are off, a signed-out visitor to the home page is now sent to sign in. The upload panel used to show anyway, and the refusal came only after choosing files. Receiving a share still needs no account, and "Back home" on a share that was not found leads to the page for entering a code.

- [`a48a9bd`](https://github.com/Xeriioo/tessera/commit/a48a9bdd16470383f9eef9e190102688322c8fcc) Thanks [@Xeriioo](https://github.com/Xeriioo)! - A share password with an accent or any other character outside ASCII now locks the share. It used to be ignored without an error, and the share was published with no password.

- [`0de9e71`](https://github.com/Xeriioo/tessera/commit/0de9e71547aea0722997aa29b6ce9c729d065b50) Thanks [@Xeriioo](https://github.com/Xeriioo)! - The upload bar fills one dot at a time. Each comes in from the right and settles at random ahead of the solid part until there are no gaps left, so the bar no longer looks stuck between two percentages.

## 1.0.1

### Patch Changes

- [#199](https://github.com/Limatura/tessera/pull/199) [`8b4485d`](https://github.com/Limatura/tessera/commit/8b4485d2e07f300cff4cd421a299ee1542db6e39) Thanks [@sao-coding](https://github.com/sao-coding)! - The upload reveal runs smoothly on phones again. The result's QR code is drawn on a canvas instead of as several hundred separately animated elements, which cost a phone most of every frame while the circle opened; the ripple looks the same. The reveal is back to how it looked before 1.0.0 ([#196](https://github.com/Limatura/tessera/issues/196) changed it and made it slower), and resizing the window or rotating the phone while the result is showing still keeps the page covered.

## 1.0.0

### Major Changes

- [#169](https://github.com/Limatura/tessera/pull/169) [`e3f5d5b`](https://github.com/Limatura/tessera/commit/e3f5d5bd312c2fe297fb2c573cf09c7e04ecd79b) Thanks [@sao-coding](https://github.com/sao-coding)! - Tessera 1.0. Anonymous and signed-in sharing, end-to-end encryption, the `tess` command-line client, the browser extension, webhooks and the admin panel are the feature set 1.0 stands for. From here on, a change that breaks the HTTP API (`openapi.json`), a configuration key or an upgrade from the previous version ships only in a new major version. Back up the database before upgrading; downgrades are not supported.

### Minor Changes

- [#169](https://github.com/Limatura/tessera/pull/169) [`e3f5d5b`](https://github.com/Limatura/tessera/commit/e3f5d5bd312c2fe297fb2c573cf09c7e04ecd79b) Thanks [@sao-coding](https://github.com/sao-coding)! - The admin panel has a Logs page for the server log: filter by level, time range and text, follow new lines as they arrive, and open an entry to see all of its fields. The log's retention and minimum level are set under Settings, Logs. It needs the `logs:read` permission, which the owner and admin roles have.

- [#187](https://github.com/Limatura/tessera/pull/187) [`fe29379`](https://github.com/Limatura/tessera/commit/fe29379e553e76d0d4d71a4e9e70fb123322a6a6) Thanks [@sao-coding](https://github.com/sao-coding)! - Bandwidth limits. `bandwidth.upload` / `bandwidth.download` cap every transfer in that direction together, and `bandwidth.upload_per_transfer` / `bandwidth.download_per_transfer` cap each one on its own, in bytes per second (`0`, the default, is unlimited). They cover share uploads (direct, `curl -T` and resumable), share downloads and the speed test, and a change applies to transfers already running. Single-file downloads that are redirected to a signed object-store URL go straight from the store and are not limited. A per-transfer cap is per connection. The new Transfer speed settings page edits them in Mbit/s and suggests half of the last speed test result from this browser as a starting value.

- [#170](https://github.com/Limatura/tessera/pull/170) [`d9060a2`](https://github.com/Limatura/tessera/commit/d9060a2ed06b2472b22650b154ca935e048bf4af) Thanks [@sao-coding](https://github.com/sao-coding)! - `GET /api/v1/capabilities` reports `public_url`, the configured `server.public_url` without its trailing slash, or `null` when it is unset. The uploader configs offered with a new API key use it, so a downloaded config points at the instance's public address instead of whichever host the browser happened to be on.

- [#171](https://github.com/Limatura/tessera/pull/171) [`a93f6f0`](https://github.com/Limatura/tessera/commit/a93f6f083c56af0cc5bfde1cfb2a806ef36df64f) Thanks [@sao-coding](https://github.com/sao-coding)! - Creating an API key that can upload offers a ShareX config (`.sxcu`) with the instance's address and the key already filled in, so setting up ShareX is one double-click. Uploads use the instance's default lifetime. The file holds the key, so keep it as private as the key itself.

- [#172](https://github.com/Limatura/tessera/pull/172) [`b963e59`](https://github.com/Limatura/tessera/commit/b963e593a6198dc506f49dbad401808d36317d9c) Thanks [@sao-coding](https://github.com/sao-coding)! - Creating an API key that can upload also offers `tessera-upload`, a POSIX `sh` script with the instance's address and the key filled in: `tessera-upload report.pdf`, `flameshot gui --raw | tessera-upload --name shot.png`, or `echo hello | tessera-upload` for a note. It prints the link and copies it with whichever of `wl-copy`, `xclip`, `xsel`, `pbcopy` or `clip.exe` exists; on a failed upload it prints the server's error and exits 1, so nothing wrong lands on the clipboard. `TESSERA_URL` and `TESSERA_TOKEN` in the environment override the values in the file, for keeping the key out of it.

- [#181](https://github.com/Limatura/tessera/pull/181) [`3670eb2`](https://github.com/Limatura/tessera/commit/3670eb2e20f4399d0b021ee9a0d990d7f15e38dd) Thanks [@sao-coding](https://github.com/sao-coding)! - A speed test page. `/speed` measures download, upload, latency and jitter against the instance, with a live trace for each direction and a gauge that ends on the measured result; the admin panel has the same test at `/admin/speed`, linked from the sidebar and the command menu. It appears where `speed.enabled` is on, and for signed-out visitors only with `speed.anonymous`. The upload is sent in parts and timed by each reply, so a proxy that buffers the request no longer makes it look instant; all the parts of one run still count as a single test against `speed.max_bytes` and `auth.throttle.speed`, whose settings now sit with the speed test on the Features page instead of the rate limits page.

### Patch Changes

- [#179](https://github.com/Limatura/tessera/pull/179) [`80abdac`](https://github.com/Limatura/tessera/commit/80abdac3aec7498a7f3b75fb7d48971dd578f7aa) Thanks [@sao-coding](https://github.com/sao-coding)! - An audit log: who signed in or failed to, who changed which setting, account, role, invite or API token, and what happened to shares (created, retrieved, downloaded, removed). Admins with the new `audit:read` permission (owner and admin roles) read it at `/admin/audit-log`, filtered by category, outcome, account, target and time, and can export it as CSV; the export is itself recorded. The users and all-shares pages link to the log filtered to one account or share. Entries are kept for `audit.retention_days` (180); share activity can be switched off with `audit.record_share_events`, sign-ins and admin changes cannot. Secrets, invite codes, typed sign-in names and wrong retrieval codes are never recorded, and an anonymous visitor's address is only kept while `share.access_log.enabled` is on.

- [#196](https://github.com/Limatura/tessera/pull/196) [`0fd183d`](https://github.com/Limatura/tessera/commit/0fd183d6d5a50fc20566b71fef1ef6fc2d64fc3a) Thanks [@sao-coding](https://github.com/sao-coding)! - The circle that opens over the page when an upload finishes no longer stutters on phones. It also re-sizes itself when the window is resized or the phone is rotated while the result is showing, instead of leaving part of the page uncovered.

- [#178](https://github.com/Limatura/tessera/pull/178) [`c27f975`](https://github.com/Limatura/tessera/commit/c27f9759995b869dd7b59c00357ec927e03e729e) Thanks [@sao-coding](https://github.com/sao-coding)! - On My shares, a long share name is cut off with an ellipsis instead of widening the table and making the page scroll sideways. The full name is still shown on hover.

## 0.3.2

### Patch Changes

- [#163](https://github.com/Limatura/tessera/pull/163) [`45ec340`](https://github.com/Limatura/tessera/commit/45ec340d2d7581292182ed1ae0265386e63a4631) Thanks [@sao-coding](https://github.com/sao-coding)! - The share settings in the admin panel have a field for `share.blocked_extensions`, the file types the instance refuses.

- [#163](https://github.com/Limatura/tessera/pull/163) [`45ec340`](https://github.com/Limatura/tessera/commit/45ec340d2d7581292182ed1ae0265386e63a4631) Thanks [@sao-coding](https://github.com/sao-coding)! - API keys and the admin panel show a name for the `logs:read` permission instead of its raw value.

- [#163](https://github.com/Limatura/tessera/pull/163) [`45ec340`](https://github.com/Limatura/tessera/commit/45ec340d2d7581292182ed1ae0265386e63a4631) Thanks [@sao-coding](https://github.com/sao-coding)! - Mermaid diagrams in shared Markdown render with Pele Mermaid, which replaces the Mermaid library and makes the web bundle smaller.

- [#151](https://github.com/Limatura/tessera/pull/151) [`79284a4`](https://github.com/Limatura/tessera/commit/79284a44b5debe38db30b1cbbd87ac1ff6a0bfca) Thanks [@sao-coding](https://github.com/sao-coding)! - The web app removes the metadata from JPEG, PNG and WebP photos before they are uploaded, the same as `tess send`, when the instance has `share.strip_metadata` on. For an end-to-end encrypted share it happens before sealing. A switch on the upload card keeps the metadata instead. The share settings in the admin panel have a switch for `share.strip_metadata`.

- [#163](https://github.com/Limatura/tessera/pull/163) [`45ec340`](https://github.com/Limatura/tessera/commit/45ec340d2d7581292182ed1ae0265386e63a4631) Thanks [@sao-coding](https://github.com/sao-coding)! - Webhooks have pages in the web app. Account settings lists your webhooks and lets you add one, pick its events, see its delivery history and remove it; the admin panel has the same for the instance's own webhooks.

## 0.3.1

No changes in this release.

## 0.3.0

### Patch Changes

- [#104](https://github.com/Limatura/tessera/pull/104) [`2da4a90`](https://github.com/Limatura/tessera/commit/2da4a90cf3422188f56d4e84690745ef5d64115c) Thanks [@sao-coding](https://github.com/sao-coding)! - My shares now shows each share's file name or title, with the code beneath it, so a share can be found without remembering its code. On phones the card's top half puts the kind and code on one line with the time left on the right. The account and My shares pages get a "Back to home" button, and the code tab's language picker shows the language's name (JavaScript) instead of its internal value (javascript).

- [#109](https://github.com/Limatura/tessera/pull/109) Thanks [@sao-coding](https://github.com/sao-coding)! - A shared audio file plays on the share page, in a player with the video player's timeline, speed menu and keyboard shortcuts. A file the browser can't decode shows a note to download it instead.

- [#108](https://github.com/Limatura/tessera/pull/108) Thanks [@sao-coding](https://github.com/sao-coding)! - The copy buttons work over plain http, such as a LAN address. They fell back to nothing where the browser has no clipboard API, and now show the checkmark only when the text was copied.

## 0.2.0

### Minor Changes

- [#84](https://github.com/Limatura/tessera/pull/84) [`1684139`](https://github.com/Limatura/tessera/commit/1684139a3705caee7694050c0e6e5a17a80a5d4e) Thanks [@sao-coding](https://github.com/sao-coding)! - A shared video now plays on the share page. The player keeps the picture covered until you press play, sizes itself to the video, and has its own controls: seeking, volume, speed, picture in picture, casting where the browser offers it, fullscreen, keyboard shortcuts and double tap to skip on phones. A file the browser can't decode shows a note to download it instead.

### Patch Changes

- [#81](https://github.com/Limatura/tessera/pull/81) [`1d70d03`](https://github.com/Limatura/tessera/commit/1d70d03f51838b10137445d94837b7907db3d280) Thanks [@sao-coding](https://github.com/sao-coding)! - An instance that doesn't allow anonymous uploads now says so when you try to upload without signing in, instead of asking you to sign in again. A failed upload also says why when the request never got an answer, or when a proxy in front of the server refused it, instead of a generic "try again".

## 0.1.0

### Minor Changes

- [#73](https://github.com/Limatura/tessera/pull/73) [`4aa8f7c`](https://github.com/Limatura/tessera/commit/4aa8f7c4e9284f6ecef69578cea7b3520bdc77d6) Thanks [@Koimsurai](https://github.com/timo9378)! - Adds `tess`, a command-line client: `tess send` (files or a directory, optional end-to-end encryption, resumes an interrupted upload), `tess get`, `tess ls`, `tess rm`, and `tess login`, which signs in through the new `/device` page in the browser. Releases now carry `tess` and server binaries for Linux, macOS and Windows, with an install script. The server also accepts uploads from plain `curl -T` and serves `/llms.txt`.

- [#57](https://github.com/Limatura/tessera/pull/57) [`2f55f94`](https://github.com/Limatura/tessera/commit/2f55f94da0e6e54170ce9870bb32410994351e59) Thanks [@sao-coding](https://github.com/sao-coding)! - The site installs as an app (PWA), with its name and colours taken from the instance's title and appearance. Installed on Android, it shows up in the system share sheet: a photo, file, link or text shared from another app opens Tessera on the matching tab, ready to upload once the lifetime, password and encryption are set. The header has an install button where the browser offers one, and on iOS it explains Share → Add to Home Screen.

- [#75](https://github.com/Limatura/tessera/pull/75) [`30be239`](https://github.com/Limatura/tessera/commit/30be2396cc5053a89a12a804e9e3c06749684818) Thanks [@sao-coding](https://github.com/sao-coding)! - `site.language` is the instance's default language for the web app as well as for share link previews, and can be set in the admin panel under Settings → Site; Simplified Chinese (`zh-CN`) can now be chosen there. A visitor's language cookie and browser language still come first. A visitor whose browser asks for none of the shipped languages used to get Traditional Chinese, and now gets the instance's default (English unless it is changed).

### Patch Changes

- [#4](https://github.com/Limatura/tessera/pull/4) [`224cb0a`](https://github.com/Limatura/tessera/commit/224cb0aae893298ae1847d8c7016978e1abfc605) Thanks [@sao-coding](https://github.com/sao-coding)! - The retrieval page (`/s`) now draws as many code boxes as `share.code_length` says, instead of a hard-coded 8; `GET /api/v1/capabilities` reports it as `code_length`. The code input asks phones for an ASCII keyboard, and the redundant Continue button is gone (a full code submits on its own). On the login page, Tab now goes username → password → "Forgot password?".

## 0.1.0-rc.2

### Minor Changes

- [#73](https://github.com/Limatura/tessera/pull/73) [`4aa8f7c`](https://github.com/Limatura/tessera/commit/4aa8f7c4e9284f6ecef69578cea7b3520bdc77d6) Thanks [@Koimsurai](https://github.com/timo9378)! - Adds `tess`, a command-line client: `tess send` (files or a directory, optional end-to-end encryption, resumes an interrupted upload), `tess get`, `tess ls`, `tess rm`, and `tess login`, which signs in through the new `/device` page in the browser. Releases now carry `tess` and server binaries for Linux, macOS and Windows, with an install script. The server also accepts uploads from plain `curl -T` and serves `/llms.txt`.

- [#57](https://github.com/Limatura/tessera/pull/57) [`2f55f94`](https://github.com/Limatura/tessera/commit/2f55f94da0e6e54170ce9870bb32410994351e59) Thanks [@sao-coding](https://github.com/sao-coding)! - The site installs as an app (PWA), with its name and colours taken from the instance's title and appearance. Installed on Android, it shows up in the system share sheet: a photo, file, link or text shared from another app opens Tessera on the matching tab, ready to upload once the lifetime, password and encryption are set. The header has an install button where the browser offers one, and on iOS it explains Share → Add to Home Screen.

## 0.1.0-rc.1

### Patch Changes

- [#4](https://github.com/Limatura/tessera/pull/4) [`224cb0a`](https://github.com/Limatura/tessera/commit/224cb0aae893298ae1847d8c7016978e1abfc605) Thanks [@sao-coding](https://github.com/sao-coding)! - The retrieval page (`/s`) now draws as many code boxes as `share.code_length` says, instead of a hard-coded 8; `GET /api/v1/capabilities` reports it as `code_length`. The code input asks phones for an ASCII keyboard, and the redundant Continue button is gone (a full code submits on its own). On the login page, Tab now goes username → password → "Forgot password?".

## 0.1.0-rc.0

No changes in this release.

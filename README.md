> Tessera is now called Okran. It continues at [Xeriioo/okran](https://github.com/Xeriioo/okran), starting at version 1.0.0, and this repository no longer changes. [How to move an instance](https://okran.app/docs/upgrade#coming-from-tessera).

<h1 align="center">
  <img src="apps/web/public/favicon.svg" alt="" width="72" height="72" /><br />
  Tessera
</h1>

<p align="center">Self-hosted file sharing from the browser or the terminal. Shares delete themselves.</p>

<p align="center">
  <img src="docs/images/send.gif" alt="Sending a video from the home page and getting its link and QR code" width="420" />
</p>

Send files, a folder, a piece of code or a link, and get a short code and a URL. Whoever has it can open the share until it expires or runs out of downloads. Then it is deleted.

Tessera is one server binary with the web interface inside. It keeps its data in SQLite, PostgreSQL or MySQL, and files on disk or in object storage.

It started as a fork of [Limatura/tessera](https://github.com/Limatura/tessera) and has its own releases since 2.0.

## Install

```sh
docker run -d --name tessera --restart unless-stopped \
  -p 12923:12923 -v tessera-data:/data ghcr.io/xeriioo/tessera:latest
```

Open <http://localhost:12923>. The first start creates an administrator and prints the password once:

```sh
docker logs tessera | grep password
```

Anonymous uploads are on and there is no storage limit. Before the server is reachable from the internet, set a limit or turn them off; the [public example](tessera.public.env.example) lists what to change.

Every version is on the [releases page](https://github.com/Xeriioo/tessera/releases) with its notes, `tess`, and the server for running without Docker.

## Sharing

<p align="center">
  <img src="docs/images/screenshot-share.png" alt="Five photos shared together, shown as a gallery" width="80%" />
</p>

- Photos and videos open as a gallery, PDFs page by page, code with its syntax highlighted.
- A share can have a lifetime, a number of downloads, a password, a title and a message.
- End-to-end encryption happens in the browser. The key is the part of the link after `#`, which the server never receives.
- Large uploads resume after a lost connection. Several files download as one archive.

With an account, a share of files can also:

- be mailed to someone, and show whether they downloaded it;
- stay for good: the link never expires, and files are added, replaced or removed behind it;
- take files from its visitors, for an album everyone fills;
- take comments and an approval. A click on a picture or a PDF page says which spot is meant.

<p align="center">
  <img src="docs/images/screenshot-review.png" alt="A picture with two numbered comments on it and the conversation beside it" width="80%" />
</p>

## Asking for files

<p align="center">
  <img src="docs/images/screenshot-received.png" alt="The received files page, with request links on the left and deliveries on the right" width="80%" />
</p>

A request link lets someone send you files without an account. What arrives is listed under that link, with who sent it and what you have not opened yet, and only you can see it. With email set up, you get a message once a delivery is complete.

## In the terminal

<p align="center">
  <img src="docs/images/tess.gif" alt="Picking files in tess, sending them, and getting a link and a QR code" width="80%" />
</p>

`tess` sends and fetches shares from Linux and Windows.

```sh
curl -fsSL https://github.com/Xeriioo/tessera/releases/latest/download/install.sh | sh
tess login https://share.example.com
```

On Arch Linux, install the package from the [latest release](https://github.com/Xeriioo/tessera/releases/latest) with `pacman -U`. For Windows, download the zip there.

```sh
tess                   # pick files in a full-screen view
tess send report.pdf --expires 7d
tess send photos/ --encrypt
echo "hello" | tess send -
git diff | tess send -            # recognised as a diff
tess send main.rs --language rust # as a snippet rather than a file
tess get P8D72PSF                 # a snippet is coloured on a terminal, untouched in a pipe
tess send photos/ --album         # others can add theirs
tess send poster.pdf --review     # others can comment and approve
tess add P8D72PSF report.pdf --replace
tess ls
tess rm P8D72PSF
```

In the full-screen view, Space marks files or folders, Ctrl-S reviews the selection and Enter sends it. F1 lists every key and F3 opens the settings, where the animations can be turned off.

Without `tess`, `curl` works too and prints the link:

```sh
curl -T report.pdf https://share.example.com/
curl -T report.pdf -H 'X-Share-Expires: 1d' -H 'X-Share-Max-Downloads: 3' https://share.example.com/
```

## Administration

<p align="center">
  <img src="docs/images/screenshot-admin.png" alt="The administration dashboard" width="80%" />
</p>

`/admin` covers users, roles and quotas, every share on the instance, sign-in with GitHub, Discord or any OpenID Connect provider, storage, email, webhooks, malware scanning and branding. Most settings apply without a restart, and `tessera-server settings` changes the same ones from the command line.

| Storage |  |
| --- | --- |
| Local disk | The default |
| S3-compatible | Tested with MinIO, Garage, RustFS, SeaweedFS, VersityGW and s3proxy |
| Azure Blob Storage | Tested with Azurite |
| Google Cloud Storage | Not covered by tests yet |
| WebDAV | Small files only, 64 KiB by default |

## Configuration

What the server needs before it starts comes from environment variables. The rest is in the admin panel.

```sh
TESSERA_SERVER__PORT=9000
TESSERA_SERVER__DATA_DIR=/var/lib/tessera
TESSERA_DATABASE__URL=postgres://tessera:secret@localhost/tessera
```

Start from the [personal](tessera.personal.env.example) or the [public](tessera.public.env.example) example. [SETTINGS.md](apps/server/SETTINGS.md) describes every setting, and there is a [systemd unit](contrib/tessera.service).

## Development

You need Rust, Node.js and pnpm.

```sh
pnpm install
pnpm --filter web build
pnpm server:dev
```

The [documentation](docs/README.md) explains how the parts work, and [openapi.json](openapi.json) is the API contract. See [CONTRIBUTING.md](.github/CONTRIBUTING.md) to help, and [SECURITY.md](.github/SECURITY.md) to report a security problem.

## License

[AGPL-3.0](LICENSE). If you run a modified Tessera for other people, you must offer them its source. See also the [privacy policy](docs/privacy.md) and the [content guidelines](docs/content-policy.md).

The server's JPEG encoder is based in part on the work of the Independent JPEG Group.

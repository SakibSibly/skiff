# Skiff

[![Build RPM](https://github.com/SakibSibly/skiff/actions/workflows/build-rpm.yml/badge.svg)](https://github.com/SakibSibly/skiff/actions/workflows/build-rpm.yml)
[![CI](https://github.com/SakibSibly/skiff/actions/workflows/ci.yml/badge.svg)](https://github.com/SakibSibly/skiff/actions/workflows/ci.yml)

A fast, local-first SSH client for Linux with a polished UI, shipped as a **native RPM** for Fedora, RHEL,
Rocky, Alma and openSUSE. No account, no telemetry: nothing leaves your machine except the connections you open.

![SFTP browser with transfer queue](docs/screenshots/sftp.png)

## Features

- **Hosts**: a dedicated, always-first **Hosts** tab with a card grid (no sidebar), nested groups you fill by
  **drag and drop** (drag one or several selected hosts onto a group card or a breadcrumb; drag groups into groups),
  an **OS icon** per host (Ubuntu, Debian, CentOS, Fedora, RHEL, Rocky, Alma, Arch, openSUSE, Alpine, Mint,
  FreeBSD, macOS, generic Linux), detected on first connect or picked in the host dialog,
  tags, fuzzy search (`Ctrl+K`), quick connect (`user@host[:port]` + Enter),
  duplicate/edit/delete, one-way import from `~/.ssh/config`.
- **Terminal**: xterm.js with the WebGL renderer, 256-colour/truecolour, 10,000-line scrollback, clickable URLs,
  `Ctrl+Shift+C` / `Ctrl+Shift+V`, resize propagation, reconnect.
- **Automatic colouring**: shell prompts (`user@host:~$`), errors, warnings, success words, IP addresses and
  timestamps are coloured with your terminal colour scheme even when the server sends no colours, like the
  preview in Settings (one checkbox turns it off).
- **Tabs**: many concurrent sessions, drag to reorder, status indicators.
- **Authentication**: password, private key (ed25519, RSA with SHA-2, ECDSA, with passphrase), SSH agent,
  keyboard-interactive (e.g. 2FA prompts).
- **Host key verification**: strict `known_hosts` checking. Unknown keys need explicit approval; a *changed* key
  blocks the connection with a loud warning and is never saved automatically.
- **SFTP**: per-tab file browser (`Ctrl+Shift+F`), recursive folder upload including empty directories, drag-and-drop
  from your file manager, download, rename, permissions, delete, and a transfer queue with progress, speed, ETA,
  cancel and overwrite/skip/keep-both conflict handling. Transfers stream, so memory stays flat.
- **Credentials**: passwords and key passphrases live in the system keyring (Secret Service), never on disk.
- **Accessibility**: larger default text, a whole-interface size setting (80-200%), terminal zoom with
  `Ctrl+=` / `Ctrl+-` / `Ctrl+0`, keyboard-operable dialogs, focus rings and reduced-motion support.
- **Themes and settings**: light/dark/system, seven terminal colour schemes, font, size, line height, cursor,
  scrollback; applied live and persisted.
- **Command palette** (`Ctrl+Shift+P`): connect, switch tabs, toggle SFTP, settings, theme.

| | |
|---|---|
| ![Host key prompt](docs/screenshots/host-key.png) | ![Command palette](docs/screenshots/palette.png) |
| ![Settings](docs/screenshots/settings.png) | ![Light theme](docs/screenshots/light.png) |

## Install

### From a release (permanent)

Download `Skiff-<version>-1.x86_64.rpm` and `SHA256SUMS` from the
[Releases](https://github.com/SakibSibly/skiff/releases) page, then:

```bash
sha256sum -c SHA256SUMS --ignore-missing
sudo dnf install ./Skiff-*.rpm
skiff --version
```

### From a CI build (expires after 24 hours)

Every push, pull request and manual run builds an RPM inside a `fedora:latest` container:

1. Open **Actions → Build RPM →** the latest run.
2. Download the `skiff-rpm-<sha>` artifact from the **Artifacts** section (GitHub wraps it in a `.zip`; unzip it).
3. Install as above. After 24 hours the artifact is deleted: re-run the workflow with **Run workflow**.

The package depends on `webkit2gtk4.1`, `gtk3`, `sqlite-libs` and `libsecret`, and recommends
`gnome-keyring` (or any Secret Service provider such as KWallet) and `jetbrains-mono-fonts`.

> **Keyring**: saving passwords needs a running, unlocked Secret Service. Without one Skiff still works; it just
> asks for the password each time.

## Usage

| Action | Shortcut |
|---|---|
| Search hosts / quick connect | `Ctrl+K` |
| New host | `Ctrl+Shift+T` |
| Command palette | `Ctrl+Shift+P` |
| Toggle file browser (SFTP) | `Ctrl+Shift+F` |
| Close tab / next tab | `Ctrl+Shift+W` / `Ctrl+Tab` |
| Go to session tab 1–8 / last tab | `Alt+1`…`Alt+8` / `Alt+9` (a number past the last tab also goes to the last) |
| Go to the Hosts tab | `Alt+0` (also `Ctrl+K`, which focuses the search) |
| Settings | `Ctrl+,` |
| Copy / paste in the terminal | `Ctrl+Shift+C` / `Ctrl+Shift+V` |
| Terminal font bigger / smaller / reset | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` (or `Ctrl` + mouse wheel) |

Plain `Ctrl+K/T/W` only act when focus is outside the terminal, because they are shell keys
(`Ctrl+W` deletes a word). The `Ctrl+Shift` variants work everywhere.

`Alt+1`…`Alt+9` switch tabs even inside the terminal, so they are not sent to the shell. That shadows readline's
`Alt+<digit>` digit-argument and the same keys in `tmux`/`weechat`/`irssi` on the remote end.

Upload by dragging files or folders from your file manager onto the window, or use the **Upload** / **Folder**
buttons in the file browser. Data is written to a `.skiff-part` temp file and renamed when complete.

Your data lives in `~/.local/share/skiff/skiff.db` (hosts, groups, tags, settings). Host keys use the standard
`~/.ssh/known_hosts`.

## Build from source

Fedora:

```bash
sudo dnf install -y rpm-build gcc gcc-c++ pkgconf-pkg-config webkit2gtk4.1-devel gtk3-devel \
  openssl-devel libappindicator-gtk3-devel librsvg2-devel libsecret-devel sqlite-devel nodejs npm
npm install -g pnpm
cargo install tauri-cli --locked

pnpm --dir ui install
cargo tauri dev                        # run with hot reload
cargo tauri build --bundles rpm        # → target/release/bundle/rpm/*.rpm
```

### Source RPM (COPR / Fedora-style, no prebuilt blobs)

`packaging/skiff.spec` builds `skiff` from source with `rpmbuild`, fully offline: crates come from `cargo vendor`
and the frontend from a pre-built `ui/dist`. It does **not** include the prebuilt GStreamer plugin that Tauri's
RPM bundler adds (see `docs/DECISIONS.md`), and it derives its library dependencies automatically.

```bash
git commit -a                                   # make-sources archives HEAD
packaging/make-sources.sh ~/skiff-sources       # needs git, cargo, pnpm, zstd
sudo dnf builddep packaging/skiff.spec
rpmbuild -ba packaging/skiff.spec --define "_sourcedir $HOME/skiff-sources"
```

For COPR, upload the resulting SRPM (about 86 MB because it carries the vendored crates).

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full workflow.

```
crates/skiff-core/   all logic, no Tauri: sessions, auth, known_hosts, SFTP, host store, secrets
src-tauri/           thin Tauri adapter (commands, events)
ui/                  Svelte 5 + TypeScript + Tailwind frontend
packaging/           desktop file, AppStream metainfo
docs/                ARCHITECTURE.md, DECISIONS.md (why things are the way they are), perf.md (measurements)
```

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
pnpm --dir ui lint && pnpm --dir ui check && pnpm --dir ui test

# integration tests against a throwaway OpenSSH container (podman or docker)
eval "$(scripts/test-sshd.sh start)"
cargo test --workspace
scripts/test-sshd.sh stop

# end-to-end UI test of the real release app (needs tauri-driver and WebKitWebDriver)
cargo build --release -p skiff --features tauri/custom-protocol
pnpm --dir ui e2e
```

Rust types shared with the UI are generated by `ts-rs` into `ui/src/lib/api/generated/` when you run
`cargo test -p skiff-core`.

## Security notes

- Host keys are checked against `~/.ssh/known_hosts`; mismatches are blocked.
- Secrets are zeroized after use, redacted in `Debug` output, stored only in the keyring, and never returned to the UI.
- The webview loads only bundled assets under a strict CSP, and only the app's own commands are permitted.
- Strong algorithms by default (AES-GCM, ChaCha20-Poly1305; no CBC or 3DES).
- Dependencies are checked in CI with `cargo audit` and `cargo deny`.

## Roadmap

Skiff was built in five milestones, which the [commit history](https://github.com/SakibSibly/skiff/commits/main) follows
and [docs/DECISIONS.md](docs/DECISIONS.md) refers to: **M0** terminal prototype, **M1** connectivity and host-key
security, **M2** host management and UI shell, **M3** SFTP, **M4** settings, themes, packaging and CI. That is the
current feature set. What comes next is up to the community, and these are good places to start:

- Port forwarding (local, remote, dynamic) and `ProxyJump` / jump hosts (`ProxyJump` is stored but not used yet)
- Split panes, snippets, session logging
- Following `Include` lines when importing `~/.ssh/config`
- Packaging: Debian/Ubuntu, Arch (AUR), Flatpak; a reverse-DNS app id such as `io.github.sakibsibly.skiff`
- Reducing idle memory (about 300 MiB with WebKitGTK; see [docs/perf.md](docs/perf.md))
- Translations, accessibility testing with screen readers, more terminal colour schemes
- macOS and Windows builds

Browse [good first issues](https://github.com/SakibSibly/skiff/labels/good%20first%20issue) or open one to discuss an
idea first.

## Contributing

Contributions of every size are welcome: bug reports, docs, features, packaging, reviews. Read
[CONTRIBUTING.md](CONTRIBUTING.md) for the setup, the checks CI runs and the commit conventions, and
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how the code fits together. Please follow the
[Code of Conduct](CODE_OF_CONDUCT.md). Security issues go through [SECURITY.md](SECURITY.md), not public issues.

## Third-party notices

The operating-system icons are path data from [Simple Icons](https://simpleicons.org) (CC0-1.0). The logos
themselves are trademarks of their respective owners and are used only to identify the operating system a host runs.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).

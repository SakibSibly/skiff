# Contributing to Skiff

Thanks for helping! Skiff is a community project: bug reports, docs fixes, UI polish, new features and packaging for
other distributions are all welcome. You don't need to ask before sending a small fix. For anything bigger, open an
issue first so we can agree on the approach before you spend the time.

Please read the [Code of Conduct](CODE_OF_CONDUCT.md); it applies everywhere in the project.

## Ways to contribute

- **Try it and report bugs.** Include your distro, the Skiff version (`skiff --version`) and what you expected.
- **Pick an issue.** Look for [`good first issue`](https://github.com/SakibSibly/skiff/labels/good%20first%20issue) and
  [`help wanted`](https://github.com/SakibSibly/skiff/labels/help%20wanted). Comment that you're taking one so nobody
  duplicates the work.
- **Improve the docs**, screenshots and translations of the README.
- **Package it** for another distribution (Debian/Ubuntu, Arch, Flatpak). See [Roadmap](README.md#roadmap).
- **Review pull requests.** Reading and testing someone else's change is a real contribution.

## Set up a development environment

You need Rust (stable), Node.js 22+, pnpm, and the WebKitGTK/GTK/libsecret/SQLite development packages. Fedora:

```bash
sudo dnf install -y gcc gcc-c++ pkgconf-pkg-config webkit2gtk4.1-devel gtk3-devel openssl-devel \
  libappindicator-gtk3-devel librsvg2-devel libsecret-devel sqlite-devel nodejs npm
npm install -g pnpm
cargo install tauri-cli --locked
```

Debian/Ubuntu: `libwebkit2gtk-4.1-dev libgtk-3-dev libsecret-1-dev libsqlite3-dev libssl-dev librsvg2-dev`.

```bash
git clone https://github.com/SakibSibly/skiff.git && cd skiff
pnpm --dir ui install
cargo tauri dev            # the app with hot reload for the UI
```

To try the real thing end to end you need an SSH server. `scripts/test-sshd.sh` starts a throwaway OpenSSH container
with a known user (`skiff` / `skiff`) using podman or docker:

```bash
eval "$(scripts/test-sshd.sh start)"      # exports SKIFF_TEST_SSH_PORT and friends
# ... connect to 127.0.0.1:$SKIFF_TEST_SSH_PORT as skiff/skiff ...
scripts/test-sshd.sh stop
```

## Where things live

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full picture. In short:

| Path | What |
|---|---|
| `crates/skiff-core/` | All logic, no Tauri: SSH sessions, auth, `known_hosts`, SFTP, host store, keyring |
| `src-tauri/` | Thin Tauri adapter: commands and per-session event channels |
| `ui/` | Svelte 5 + TypeScript + Tailwind frontend |
| `packaging/` | RPM spec, desktop file, AppStream metadata |
| `docs/DECISIONS.md` | Why things are the way they are. Add an entry when you make a non-obvious choice |

## The change workflow

1. **Branch** from `main`: `git switch -c fix/short-description`.
2. **Make a focused change.** One logical change per pull request; unrelated cleanups go in their own.
3. **Run the checks** CI will run (all of them must pass):

   ```bash
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   pnpm --dir ui lint && pnpm --dir ui format:check && pnpm --dir ui check && pnpm --dir ui test

   # Rust tests, including integration tests against a real sshd
   eval "$(scripts/test-sshd.sh start)"
   cargo test --workspace
   scripts/test-sshd.sh stop
   ```

   `pnpm --dir ui format` and `cargo fmt --all` fix formatting for you.
4. **Add tests.** Pure logic gets a unit test (Rust `#[cfg(test)]`, or `ui/src/lib/util/util.test.ts` for UI helpers).
   Behaviour that crosses the SSH boundary gets an integration test in `crates/skiff-core/tests/`. A user-visible UI
   flow can be added to the end-to-end script `ui/e2e/run.mjs` (it drives the release build through `tauri-driver`;
   not part of CI because it needs a display):

   ```bash
   cargo build --release -p skiff --features tauri/custom-protocol
   pnpm --dir ui e2e
   ```
5. **Keep generated files in sync.** The TypeScript types in `ui/src/lib/api/generated/` are produced from Rust by
   `ts-rs` when you run `cargo test -p skiff-core`. Commit the result if you changed a shared type; CI fails on a diff.
6. **Update the docs** if behaviour or shortcuts change (README, `docs/DECISIONS.md`).
7. **Open a pull request** and fill in the template. Explain *why*, and how you tested it. Screenshots help for UI.

### Commit messages

We use [Conventional Commits](https://www.conventionalcommits.org/): `feat:`, `fix:`, `docs:`, `chore:`,
`refactor:`, `test:`, `perf:`. The subject is imperative and under about 72 characters; the body says why, not what.
Keep related changes (code, tests, docs) in the same commit, and unrelated changes in separate ones, so that
`git log` reads as the story of the project. Don't mix a refactor with a behaviour change.

## Project rules of thumb

- **Security first.** Secrets never leave the keyring/backend, are zeroized after use and never logged. Host key
  mismatches must block. See [SECURITY.md](SECURITY.md). If a change touches auth, `known_hosts` or the keyring, say
  so in the pull request.
- **Core vs adapter.** New logic belongs in `skiff-core` and is tested there; `src-tauri` only translates.
- **Keyboard shortcuts** must not steal common shell keys (`Ctrl+W`, `Ctrl+C`...) inside the terminal. See the
  shortcut notes in the README and `docs/DECISIONS.md`.
- **No telemetry, no network calls** other than the SSH connections the user opens.
- **Dependencies:** keep them few; `cargo deny` and `cargo audit` run in CI, and licences must stay GPL-3.0-compatible.

## Licence

By contributing you agree that your contribution is licensed under [GPL-3.0-or-later](LICENSE), the project licence.

# Architecture

Skiff is a Tauri 2 desktop app: a Rust backend and a Svelte frontend in the system WebKitGTK webview.

```
 ┌────────────── ui/ (Svelte 5, TypeScript, Tailwind) ──────────────┐
 │  components/  stores/ (hosts, tabs, settings)  api/ (invoke)     │
 │  xterm.js terminal + WebGL/DOM renderer, keyword highlighter     │
 └───────────────▲──────────────────────────────┬───────────────────┘
        events / output bytes                 commands (invoke)
        (Tauri Channel)                           │
 ┌───────────────┴──────────────────────────────▼───────────────────┐
 │ src-tauri/   thin adapter: commands.rs, interaction.rs (prompts) │
 └───────────────▲──────────────────────────────┬───────────────────┘
                 │                              │
 ┌───────────────┴──────────────────────────────▼───────────────────┐
 │ crates/skiff-core   (no Tauri, fully testable)                   │
 │  session.rs   russh client: auth, PTY, channels, flow control    │
 │  known_hosts  host key verification   secrets  keyring store     │
 │  sftp.rs      browse, streaming transfers, conflicts             │
 │  hosts.rs     SQLite host/group/settings store (+ migrations)    │
 │  ssh_config   ~/.ssh/config importer  error.rs  typed errors     │
 └──────────────────────────────────────────────────────────────────┘
```

## Principles

- **All logic in `skiff-core`.** The adapter only converts types and forwards events, so behaviour can be tested
  against a real `sshd` without a GUI (`crates/skiff-core/tests/`).
- **Types are shared, not duplicated.** Rust structs annotated with `ts-rs` generate `ui/src/lib/api/generated/*.ts`
  when you run `cargo test -p skiff-core`. The generated files are committed; CI fails if they drift.
- **Secrets stay in the backend.** The UI can set, delete and check for a stored secret; connecting reads it from the
  keyring inside the backend. The one exception is the host edit form, which reads a stored password back on request so
  it can be shown to its owner.

## Life of a connection

1. The UI calls `session_open` with the host parameters and a per-session `Channel`. A channel is used rather than
   global events because prompts (unknown host key, keyboard-interactive) arrive *during* the open call, before a
   session id exists.
2. `skiff-core` connects with russh, verifies the host key against `~/.ssh/known_hosts` (asking the UI through the
   channel for unknown keys), authenticates (agent, key, password, keyboard-interactive) and requests a PTY.
3. Remote output is coalesced into frames (32 KiB / a few ms) and sent as raw bytes through a Tauri `Channel`.
   The UI writes them to xterm.js and **acks** after parsing; the backend pauses at 4 MiB in flight. Without this,
   a fast `cat` overruns xterm.js's write buffer and loses data.
4. Keystrokes go back with `session_write`; resizes with `session_resize`.
5. SFTP opens a second channel on the same connection and reports progress through its own channel.

## Frontend layout

- `App.svelte`: window-level shortcuts, command palette actions, layout.
- `components/HostsPage.svelte`: the pinned Hosts tab (card grid, breadcrumbs, drag-and-drop moves, selection).
- `stores/*.svelte.ts`: Svelte 5 rune state for hosts, tabs and persisted settings.
- `components/Terminal.svelte`: xterm.js setup, keyboard handling, renderer choice. Every open tab keeps its terminal
  mounted (hidden) so scrollback survives tab switches.
- `lib/terminal/`: keyword/prompt highlighter, drawn with xterm decorations; the byte stream is never modified.
- `lib/util/`: small pure helpers with unit tests (`util.test.ts`).

## Tests

| Layer | Where | Run |
|---|---|---|
| Rust unit | next to the code | `cargo test --workspace` |
| Rust integration (real sshd) | `crates/skiff-core/tests/` | start `scripts/test-sshd.sh`, then `cargo test --workspace` |
| UI unit | `ui/src/lib/util/util.test.ts` | `pnpm --dir ui test` |
| UI end to end (release app, WebDriver) | `ui/e2e/run.mjs` | `pnpm --dir ui e2e` (needs a display) |
| Performance | `ui/e2e/perf.mjs`, [perf.md](perf.md) | `pnpm --dir ui exec node e2e/perf.mjs` |

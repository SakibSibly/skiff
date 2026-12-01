# Decisions and spec deviations

- **M0, `check_server_key` accepts all keys** in the spike. Strict `known_hosts` verification lands in M1 (§7.4); do not ship before that.
- **M0, output flow control** added (frontend acks, 2 MiB high-water mark). Not in spec; required by xterm.js write-buffer limit.
- **M0, `session_open` takes a params struct** (clippy `too_many_arguments`).
- **TypeScript 7.0.2** triggers a pnpm peer-dependency warning (likely from svelte-check / vite-plugin-svelte). Revisit if tooling breaks; pin to TS 5.x if needed.
- **M0, idle RAM 254 MiB vs 150 MiB budget**: open, tune in M4. See `docs/perf.md`.
- **TypeScript pinned to ~6.0** because `svelte-check` 4.x rejects TypeScript 7 (supersedes the TS 7 note above).
- **M0 bench harness removed** (`SKIFF_BENCH`, `bench_*` commands); see git history at `1c4c4ee` and `docs/perf.md`.
- **M1, session status and prompts use a per-session Tauri `Channel<UiEvent>`** instead of the spec's `session://<id>/status` events. The session id doesn't exist until `session_open` resolves, but prompts (host key, keyboard-interactive) must be delivered *during* open; a channel passed with the call has no id race. `hostkey_respond(prompt_id, ...)` and `kbd_respond` are as specced.
- **M1, reconnect** is the UI re-invoking `session_open` with the same parameters (a new SSH connection and session id); there is no hidden auto-reconnect.
- **M1, host-key mismatch is never persisted**, even if the user chooses "connect anyway"; that allows a single session only. Unknown keys are persisted only if the user ticks "Remember".
- **M1, own `known_hosts::learn`** because russh's writer adds a blank first line to an empty file. Reading (including hashed hostnames) uses russh's parser. Only plain entries are written.
- **M1, keyboard-interactive** runs as a fallback after a rejected password when the server offers it; a single hidden prompt is answered with the password automatically, anything else goes to a generic prompt dialog.
- **M1, secrets** are write-only from the UI (`secret_set/delete/exists`; no getter). The adapter reads them from the keyring directly. `keyring` 4.x `v1` feature (Secret Service via zbus) works on this machine; verified by an `--ignored` test.
- **M1, interim host ids** in the connect form come from `localStorage` until the SQLite host store lands in M2.

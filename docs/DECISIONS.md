# Decisions and spec deviations

- **M0, `check_server_key` accepts all keys** in the spike. Strict `known_hosts` verification lands in M1 (§7.4); do not ship before that.
- **M0, output flow control** added (frontend acks, 2 MiB high-water mark). Not in spec; required by xterm.js write-buffer limit.
- **M0, `session_open` takes a params struct** (clippy `too_many_arguments`).
- **TypeScript 7.0.2** triggers a pnpm peer-dependency warning (likely from svelte-check / vite-plugin-svelte). Revisit if tooling breaks; pin to TS 5.x if needed.
- **M0, idle RAM 254 MiB vs 150 MiB budget**: open, tune in M4. See `docs/perf.md`.

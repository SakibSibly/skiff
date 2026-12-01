# M0 performance spike

Release build (`cargo build --release -p skiff --features tauri/custom-protocol`), Fedora, Wayland,
WebKitGTK 2.54.3, xterm.js 6.0.0 + WebGL addon (WebGL initialised OK), SSH to a local
`linuxserver/openssh-server` container over loopback, password auth.

| Test | Result | Budget (§9) |
|------|--------|-------------|
| `cat` 51 MB base64 text | 49.0 MiB in 1.66 s = **29.4 MiB/s**, max frame gap 59 ms | > 20 MB/s, no UI freeze: **PASS** |
| `cat` 5M lines of `y` (10 MB, worst-case scrolling) | 9.5 MiB in 4.01 s = **2.4 MiB/s**, max frame gap 64 ms | UI never froze, but throughput is line-bound: **informational** |
| Idle RAM, 1 tab (PSS, process tree) | **254 MiB** (skiff 88, WebKitWebProcess 152, NetworkProcess 20) | < 150 MB: **MISS** |
| Release binary | 16.9 MiB | RPM < 25 MB: likely OK, unverified |
| Cold start | not measured yet | < 1.0 s |

## Findings

1. **Flow control is mandatory.** Without it xterm.js throws `write data discarded` (its write buffer
   caps at 50 MB) and output is lost. The adapter now tracks bytes in flight to the UI; the UI acks
   after xterm has parsed each chunk (batched, >= 128 KiB or 50 ms), and the backend pauses at 2 MiB
   in flight. That propagates back through the bounded mpsc to the SSH channel window.
2. **Terminal data path works as designed**: raw bytes over `tauri::ipc::Channel<InvokeResponseBody>`
   (arrive as `ArrayBuffer`), output coalesced to 16 KiB / 8 ms frames, no JSON or base64.
3. **Idle memory misses the 150 MB budget** in this configuration, mostly the WebKit web process.
   Not yet tuned (scrollback 10k lines, WebGL texture atlas, dev tooling). To be re-checked in M4.
4. The `yes`-style case is dominated by per-line scroll cost in xterm, not by IPC.

## Decision requested

Throughput and responsiveness pass; RAM is over budget by ~100 MiB. Recommend continuing on the
current stack and treating RAM as an M4 tuning item (see `docs/DECISIONS.md`).

## Reproduce

Spike-only harness: `SKIFF_BENCH='{"host":...,"cmds":[{"name","cmd","bytes"}]}' ./target/release/skiff`
(`ui/src/lib/bench.ts`, `bench_*` commands). Remove after M0.

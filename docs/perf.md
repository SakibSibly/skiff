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

## M3: SFTP throughput and memory

Loopback to the same `linuxserver/openssh-server` container, 2 GiB file, release build
(`SKIFF_TEST_BIG=1 cargo test --release -p skiff-core --test sftp_integration large_upload -- --nocapture`).

| Test | Skiff | `scp` CLI | Budget |
|------|-------|-----------|--------|
| Upload 2 GiB | **650 MiB/s** | 642 MiB/s | within ~80% of CLI: **PASS** |
| Download 2 GiB | **598 MiB/s** | 595 MiB/s | within ~80% of CLI: **PASS** |
| RSS growth during a 2 GiB upload | **+1 MiB** (7 → 9 MiB peak in the test process) | n/a | < +50 MB: **PASS** |

Findings:
- Cipher choice dominated. With russh's default order (ChaCha20-Poly1305 first) uploads ran at ~420-455 MiB/s
  (about 66-71% of scp). Preferring AES-GCM (hardware accelerated) lifted that to scp parity, so the client now
  offers AES-256-GCM, AES-128-GCM, ChaCha20-Poly1305, then AES-CTR as a fallback for old servers.
- SFTP write packet size (60/120/250 KiB) and concurrent writes (16/32) made no measurable difference; kept 60 KiB / 16.
- Memory stays flat because transfers stream through a 256 KiB buffer and russh-sftp bounds in-flight requests.
- Cancel of a 1 GiB upload takes well under 3 s and removes the partial `.skiff-part` file (tested).

## M4 re-check (release build, one connected tab, quiet machine)

Measured with `pnpm --dir ui exec node e2e/perf.mjs` against the local test sshd (PSS = proportional set size summed over the process tree).

| Metric | Result | Budget (§9) |
|--------|--------|-------------|
| Window mapped | ~0.1 s | |
| First screen visible (webview) | ~0.21 s after page load, so ~0.3-0.4 s cold start | < 1.0 s: **PASS** |
| `cat` 49 MiB through the terminal (end to end, remote `cat` duration) | 26-39 MiB/s steady state (first run after a build is slower, ~19) | > 20 MB/s: **PASS** |
| Idle RAM, no tabs | ~246 MiB PSS | < 150 MB: **MISS** |
| Idle RAM, 1 connected tab | ~295-305 MiB PSS (skiff 97, WebKitWebProcess ~180, WebKitNetworkProcess 21, glycin 7) | < 150 MB: **MISS** |
| RPM size | 7.7 MiB | < 25 MB: **PASS** |
| SFTP throughput / memory | see M3 section | **PASS** |

Tuning done:
- Flow control retuned from 2 MiB / 16 KiB frames to **4 MiB in flight / 32 KiB frames**: typical `cat` throughput went from 14-27 MiB/s to 28-39 MiB/s (8 MiB/64 KiB gave 20-30).
- `WEBKIT_DISABLE_COMPOSITING_MODE` and `WEBKIT_DISABLE_DMABUF_RENDERER` made no useful difference to memory or speed.
- Disabling the WebGL renderer saves only ~23 MiB (305 to 282 MiB) and does not change throughput noticeably; WebGL stays (spec choice, smoother heavy output).

**The RAM budget is not met and is not reachable with WebKitGTK.** An empty WebKit page already costs roughly 150 MiB in the web process plus the shared WebKit/GTK libraries mapped into the app process. Options (your call, I have not changed the stack): (1) accept and relax the budget to ~350 MiB, (2) keep the stack but ship it as is and document the footprint, (3) a native toolkit with VTE/Qt would fit the budget but is a rewrite.

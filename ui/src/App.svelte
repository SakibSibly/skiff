<script lang="ts">
  import { Terminal } from '@xterm/xterm';
  import { FitAddon } from '@xterm/addon-fit';
  import { WebLinksAddon } from '@xterm/addon-web-links';
  import { WebglAddon } from '@xterm/addon-webgl';
  import '@xterm/xterm/css/xterm.css';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { openSession, writeSession, resizeSession, ackSession } from './lib/api/session';
  import { runBench } from './lib/bench';

  let host = $state('127.0.0.1');
  let port = $state(22);
  let username = $state('');
  let password = $state('');
  let error = $state('');
  let connected = $state(false);
  let stats = $state('');
  let benchCfg: any = null;
  let termEl: HTMLDivElement | undefined = $state();

  onMount(async () => {
    window.addEventListener('error', (e) => invoke('bench_log', { text: 'error: ' + e.message }));
    window.addEventListener('unhandledrejection', (e) => invoke('bench_log', { text: 'rejection: ' + String(e.reason) }));
    invoke('bench_log', { text: 'mounted' });
    const raw = await invoke<string | null>('bench_config');
    if (raw) {
      benchCfg = JSON.parse(raw);
      ({ host, port, username, password } = benchCfg);
      connect();
    }
  });

  async function connect() {
    error = '';
    const term = new Terminal({
      scrollback: 10000,
      fontFamily: 'JetBrains Mono, monospace',
      fontSize: 14,
      cursorBlink: true,
      allowProposedApi: true,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.loadAddon(new WebLinksAddon());
    connected = true;
    await Promise.resolve();
    term.open(termEl!);
    try {
      term.loadAddon(new WebglAddon());
      invoke('bench_log', { text: 'webgl ok' });
    } catch (e) {
      invoke('bench_log', { text: 'webgl FAILED: ' + e });
    }
    fit.fit();

    let sid = '';
    let pendingAck = 0;
    let bytes = 0;
    let t0 = 0;
    let last = 0;
    try {
      const id = await openSession(
        { host, port, username, password, cols: term.cols, rows: term.rows },
        (b) => {
          const now = performance.now();
          if (!t0) t0 = now;
          bytes += b.length;
          last = now;
          const n = b.length;
          term.write(b, () => {
            // Ack in batches so acks don't dominate IPC traffic.
            pendingAck += n;
            if (pendingAck >= 128 * 1024) {
              ackSession(sid, pendingAck);
              pendingAck = 0;
            }
            const el = (last - t0) / 1000;
            if (el > 0.5) stats = `${(bytes / 1048576).toFixed(1)} MiB in ${el.toFixed(2)}s = ${(bytes / 1048576 / el).toFixed(1)} MiB/s`;
          });
        },
      );
      sid = id;
      setInterval(() => {
        if (pendingAck) {
          ackSession(id, pendingAck);
          pendingAck = 0;
        }
      }, 50);
      const enc = new TextEncoder();
      term.onData((d) => writeSession(id, enc.encode(d)));
      term.onBinary((d) => writeSession(id, Uint8Array.from(d, (c) => c.charCodeAt(0))));
      term.onResize(({ cols, rows }) => resizeSession(id, cols, rows));
      new ResizeObserver(() => fit.fit()).observe(termEl!);
      term.focus();
      if (benchCfg) runBench(term, id, benchCfg, (r) => (stats = r));
    } catch (e: any) {
      error = e?.message ?? String(e);
      invoke('bench_log', { text: 'connect failed: ' + JSON.stringify(e) });
      connected = false;
      term.dispose();
    }
  }
</script>

{#if !connected}
  <form class="login" onsubmit={(e) => { e.preventDefault(); connect(); }}>
    <h1>Skiff</h1>
    <label>Host <input bind:value={host} required /></label>
    <label>Port <input type="number" bind:value={port} min="1" max="65535" required /></label>
    <label>User <input bind:value={username} required /></label>
    <label>Password <input type="password" bind:value={password} /></label>
    {#if error}<p class="err">{error}</p>{/if}
    <button>Connect</button>
  </form>
{:else}
  <div class="term" bind:this={termEl}></div>
  <div class="status">{stats}</div>
{/if}

<style>
  .login { max-width: 320px; margin: 10vh auto; display: grid; gap: 12px; }
  label { display: grid; gap: 4px; color: var(--muted); }
  input { padding: 8px; border-radius: var(--radius); border: 1px solid var(--border); background: #1b2030; color: var(--fg); }
  button { padding: 10px; border: 0; border-radius: var(--radius); background: var(--accent); color: #07201c; font-weight: 600; cursor: pointer; }
  .err { color: #f87171; margin: 0; }
  .term { position: fixed; inset: 0 0 22px 0; padding: 4px; }
  .status { position: fixed; left: 0; right: 0; bottom: 0; height: 22px; padding: 0 8px; color: var(--muted); font-size: 12px; line-height: 22px; border-top: 1px solid var(--border); }
</style>

<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { Terminal } from '@xterm/xterm';
  import { FitAddon } from '@xterm/addon-fit';
  import { WebLinksAddon } from '@xterm/addon-web-links';
  import { WebglAddon } from '@xterm/addon-webgl';
  import '@xterm/xterm/css/xterm.css';
  import {
    openSession, writeSession, resizeSession, closeSession, ackSession,
    hostkeyRespond, kbdRespond,
    type OpenParams, type UiEvent, type AppError,
  } from '../api/session';

  let { params, onexit }: { params: Omit<OpenParams, 'cols' | 'rows'>; onexit: () => void } = $props();

  type HostKeyPrompt = Extract<UiEvent, { type: 'hostkey_prompt' }>;
  type KbdPrompt = Extract<UiEvent, { type: 'kbd_prompt' }>;

  let el: HTMLDivElement;
  let term: Terminal;
  let fit: FitAddon;
  let sid: string | null = null;
  let pendingAck = 0;
  let ackTimer: ReturnType<typeof setInterval> | undefined;
  let ro: ResizeObserver | undefined;

  let status = $state<'connecting' | 'authenticating' | 'connected' | 'disconnected'>('connecting');
  let reason = $state<string | null>(null);
  let error = $state<AppError | null>(null);
  let hostKey = $state<HostKeyPrompt | null>(null);
  let acknowledged = $state(false);
  let remember = $state(true);
  let kbd = $state<KbdPrompt | null>(null);
  let kbdAnswers = $state<string[]>([]);
  // Secret entry (password / key passphrase) when none is stored.
  let secretNeeded = $state<'password' | 'passphrase' | null>(null);
  let secretValue = $state('');
  let saveSecret = $state(false);
  // svelte-ignore state_referenced_locally
  let current = $state({ ...params });

  function onEvent(e: UiEvent) {
    if (e.type === 'status') {
      status = e.state;
      reason = e.reason;
      if (e.state === 'disconnected') {
        term.write(`\r\n\x1b[31m[Disconnected${e.reason ? ': ' + e.reason : ''}]\x1b[0m\r\n`);
      }
    } else if (e.type === 'hostkey_prompt') {
      hostKey = e;
      acknowledged = false;
      remember = true;
    } else if (e.type === 'kbd_prompt') {
      kbd = e;
      kbdAnswers = e.prompts.map(() => '');
    }
  }

  async function connect() {
    error = null;
    status = 'connecting';
    sid = null;
    try {
      sid = await openSession(
        { ...current, cols: term.cols, rows: term.rows },
        (b) => {
          const n = b.length;
          term.write(b, () => {
            // Ack in batches so acks don't dominate IPC traffic.
            pendingAck += n;
            if (pendingAck >= 128 * 1024) flushAck();
          });
        },
        onEvent,
      );
      status = 'connected';
      term.focus();
    } catch (e) {
      const err = e as AppError;
      if (err?.code === 'password_required') { secretNeeded = 'password'; return; }
      if (err?.code === 'passphrase_required' || err?.code === 'bad_passphrase') {
        secretNeeded = 'passphrase';
        if (err.code === 'bad_passphrase') error = err;
        return;
      }
      error = err ?? { code: 'unknown', message: String(e) };
      status = 'disconnected';
    }
  }

  function flushAck() {
    if (sid && pendingAck) {
      ackSession(sid, pendingAck);
      pendingAck = 0;
    }
  }

  function submitSecret() {
    if (secretNeeded === 'password') current.auth = { kind: 'password', password: secretValue };
    else if (current.auth.kind === 'key') current.auth = { ...current.auth, passphrase: secretValue };
    current.save_secret = saveSecret && !!current.host_id;
    secretNeeded = null;
    secretValue = '';
    connect();
  }

  function answerHostKey(accept: boolean) {
    if (!hostKey) return;
    hostkeyRespond(hostKey.prompt_id, accept, accept && !hostKey.is_changed && remember);
    hostKey = null;
  }

  function answerKbd(ok: boolean) {
    if (!kbd) return;
    kbdRespond(kbd.prompt_id, ok ? kbdAnswers : null);
    kbd = null;
  }

  function reconnect() {
    term.write('\r\n\x1b[2m[Reconnecting…]\x1b[0m\r\n');
    connect();
  }

  onMount(() => {
    term = new Terminal({
      scrollback: 10000,
      fontFamily: 'JetBrains Mono, monospace',
      fontSize: 14,
      cursorBlink: true,
      allowProposedApi: true,
    });
    fit = new FitAddon();
    term.loadAddon(fit);
    term.loadAddon(new WebLinksAddon());
    term.open(el);
    try {
      term.loadAddon(new WebglAddon());
    } catch {
      /* falls back to the DOM renderer */
    }
    fit.fit();

    const enc = new TextEncoder();
    term.onData((d) => sid && writeSession(sid, enc.encode(d)));
    term.onBinary((d) => sid && writeSession(sid, Uint8Array.from(d, (c) => c.charCodeAt(0))));
    term.onResize(({ cols, rows }) => sid && resizeSession(sid, cols, rows));
    ro = new ResizeObserver(() => fit.fit());
    ro.observe(el);
    ackTimer = setInterval(flushAck, 50);
    connect();
  });

  onDestroy(() => {
    clearInterval(ackTimer);
    ro?.disconnect();
    if (sid) closeSession(sid);
    term?.dispose();
  });

  const stateLabel = $derived(
    status === 'connected' ? 'Connected' : status === 'disconnected' ? 'Disconnected' : status === 'authenticating' ? 'Authenticating…' : 'Connecting…',
  );
</script>

<div class="wrap">
  <div class="bar">
    <span class="dot {status}"></span>
    <span>{current.username}@{current.host}:{current.port}</span>
    <span class="muted">{stateLabel}{reason ? ` — ${reason}` : ''}</span>
    <span class="spacer"></span>
    {#if status === 'disconnected'}<button onclick={reconnect}>Reconnect</button>{/if}
    <button class="ghost" onclick={onexit}>Close</button>
  </div>
  <div class="term" bind:this={el}></div>

  {#if error}
    <div class="toast" role="alert"><strong>{error.code.replaceAll('_', ' ')}</strong>: {error.message}</div>
  {/if}

  {#if hostKey}
    <div class="modal" role="dialog" aria-modal="true" aria-labelledby="hk-title">
      <div class="card" class:danger={hostKey.is_changed}>
        {#if hostKey.is_changed}
          <h2 id="hk-title">⚠ HOST KEY HAS CHANGED</h2>
          <p>
            The identity of <b>{hostKey.host}:{hostKey.port}</b> is different from the one on record. This can mean
            someone is intercepting your connection (a man-in-the-middle attack), or the server was reinstalled.
          </p>
          <dl>
            <dt>Recorded</dt><dd>{hostKey.old_fingerprint}</dd>
            <dt>Presented now</dt><dd>{hostKey.fingerprint_sha256}</dd>
            <dt>Type</dt><dd>{hostKey.key_type}</dd>
          </dl>
          <label class="check">
            <input type="checkbox" bind:checked={acknowledged} />
            I understand the risk and have verified this change with the server's administrator.
          </label>
          <p class="muted">The new key will NOT be saved. Edit known_hosts to trust it permanently.</p>
          <div class="actions">
            <!-- svelte-ignore a11y_autofocus -->
            <button autofocus onclick={() => answerHostKey(false)}>Cancel</button>
            <button class="danger-btn" disabled={!acknowledged} onclick={() => answerHostKey(true)}>
              Connect anyway (unsafe, this once)
            </button>
          </div>
        {:else}
          <h2 id="hk-title">Unknown host</h2>
          <p>The authenticity of <b>{hostKey.host}:{hostKey.port}</b> can't be established.</p>
          <dl>
            <dt>Type</dt><dd>{hostKey.key_type}</dd>
            <dt>SHA256</dt><dd>{hostKey.fingerprint_sha256}</dd>
          </dl>
          <label class="check"><input type="checkbox" bind:checked={remember} /> Remember this host (add to known_hosts)</label>
          <div class="actions">
            <!-- svelte-ignore a11y_autofocus -->
            <button autofocus onclick={() => answerHostKey(false)}>Cancel</button>
            <button class="primary" onclick={() => answerHostKey(true)}>Accept and continue</button>
          </div>
        {/if}
      </div>
    </div>
  {/if}

  {#if kbd}
    <div class="modal" role="dialog" aria-modal="true" aria-labelledby="kbd-title">
      <form class="card" onsubmit={(e) => { e.preventDefault(); answerKbd(true); }}>
        <h2 id="kbd-title">{kbd.name || 'Authentication required'}</h2>
        {#if kbd.instructions}<p class="muted">{kbd.instructions}</p>{/if}
        {#each kbd.prompts as p, i}
          <label>{p.text}
            <input type={p.echo ? 'text' : 'password'} bind:value={kbdAnswers[i]} autocomplete="off" />
          </label>
        {/each}
        <div class="actions">
          <button type="button" onclick={() => answerKbd(false)}>Cancel</button>
          <button class="primary">Submit</button>
        </div>
      </form>
    </div>
  {/if}

  {#if secretNeeded}
    <div class="modal" role="dialog" aria-modal="true" aria-labelledby="sec-title">
      <form class="card" onsubmit={(e) => { e.preventDefault(); submitSecret(); }}>
        <h2 id="sec-title">{secretNeeded === 'password' ? 'Password' : 'Key passphrase'}</h2>
        {#if error}<p class="err">{error.message}</p>{/if}
        <label>{secretNeeded === 'password' ? `Password for ${current.username}@${current.host}` : 'Passphrase for the private key'}
          <!-- svelte-ignore a11y_autofocus -->
          <input type="password" bind:value={secretValue} autofocus autocomplete="off" />
        </label>
        {#if current.host_id}
          <label class="check"><input type="checkbox" bind:checked={saveSecret} /> Save in keyring</label>
        {/if}
        <div class="actions">
          <button type="button" onclick={onexit}>Cancel</button>
          <button class="primary">Connect</button>
        </div>
      </form>
    </div>
  {/if}
</div>

<style>
  .wrap { position: fixed; inset: 0; display: flex; flex-direction: column; }
  .bar { display: flex; align-items: center; gap: 10px; padding: 6px 10px; border-bottom: 1px solid var(--border); font-size: 13px; }
  .spacer { flex: 1; }
  .muted { color: var(--muted); }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--muted); }
  .dot.connected { background: #34d399; }
  .dot.connecting, .dot.authenticating { background: #fbbf24; }
  .dot.disconnected { background: #f87171; }
  .term { flex: 1; min-height: 0; padding: 4px; }
  button { padding: 5px 12px; border-radius: var(--radius); border: 1px solid var(--border); background: #1b2030; color: var(--fg); cursor: pointer; }
  button.ghost { background: transparent; }
  button.primary { background: var(--accent); color: #07201c; border-color: transparent; font-weight: 600; }
  button.danger-btn { background: #b91c1c; border-color: transparent; color: white; }
  button:disabled { opacity: 0.45; cursor: not-allowed; }
  button:focus-visible, input:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .toast { position: fixed; bottom: 16px; left: 50%; transform: translateX(-50%); background: #3b1d1d; border: 1px solid #7f1d1d; padding: 10px 14px; border-radius: var(--radius); max-width: 80vw; }
  .modal { position: fixed; inset: 0; background: rgba(0,0,0,.55); display: grid; place-items: center; z-index: 10; }
  .card { background: #1b2030; border: 1px solid var(--border); border-radius: 12px; padding: 20px; width: min(520px, 92vw); display: grid; gap: 12px; box-shadow: 0 20px 50px rgba(0,0,0,.5); }
  .card.danger { border-color: #dc2626; box-shadow: 0 0 0 2px #7f1d1d, 0 20px 50px rgba(0,0,0,.5); }
  h2 { margin: 0; font-size: 17px; }
  .card.danger h2 { color: #f87171; }
  p { margin: 0; line-height: 1.45; }
  dl { display: grid; grid-template-columns: max-content 1fr; gap: 4px 12px; margin: 0; }
  dt { color: var(--muted); }
  dd { margin: 0; font-family: monospace; word-break: break-all; }
  label { display: grid; gap: 4px; color: var(--muted); }
  label.check { display: flex; gap: 8px; align-items: flex-start; color: var(--fg); }
  input[type='password'], input[type='text'] { padding: 8px; border-radius: var(--radius); border: 1px solid var(--border); background: #11141c; color: var(--fg); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
  .err { color: #f87171; }
</style>

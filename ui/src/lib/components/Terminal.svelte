<script lang="ts">
  import { onMount, onDestroy, untrack } from 'svelte';
  import { Terminal } from '@xterm/xterm';
  import { FitAddon } from '@xterm/addon-fit';
  import { WebLinksAddon } from '@xterm/addon-web-links';
  import { WebglAddon } from '@xterm/addon-webgl';
  import { RotateCw, TriangleAlert } from '@lucide/svelte';
  import '@xterm/xterm/css/xterm.css';
  import Modal from './Modal.svelte';
  import {
    openSession, writeSession, resizeSession, closeSession, ackSession,
    hostkeyRespond, kbdRespond,
    type UiEvent, type AppError,
  } from '../api/session';
  import { tabsStore, type Tab } from '../stores/tabs.svelte';
  import { settings } from '../stores/settings.svelte';
  import { hostsStore } from '../stores/hosts.svelte';

  let { tab, active }: { tab: Tab; active: boolean } = $props();

  type HostKeyPrompt = Extract<UiEvent, { type: 'hostkey_prompt' }>;
  type KbdPrompt = Extract<UiEvent, { type: 'kbd_prompt' }>;

  let el: HTMLDivElement;
  let term: Terminal;
  let fit: FitAddon;
  let sid: string | null = null;
  let pendingAck = 0;
  let ackTimer: ReturnType<typeof setInterval> | undefined;
  let ro: ResizeObserver | undefined;

  let reason = $state<string | null>(null);
  let error = $state<AppError | null>(null);
  let hostKey = $state<HostKeyPrompt | null>(null);
  let acknowledged = $state(false);
  let remember = $state(true);
  let kbd = $state<KbdPrompt | null>(null);
  let kbdAnswers = $state<string[]>([]);
  let secretNeeded = $state<'password' | 'passphrase' | null>(null);
  let secretValue = $state('');
  let saveSecret = $state(false);
  // Working copy: a prompted password/passphrase lives only here, for this tab.
  let current = $state(untrack(() => structuredClone($state.snapshot(tab.params))));

  const DARK = { background: '#0f1218', foreground: '#e5e9f0', cursor: '#5eead4', selectionBackground: '#33415588' };
  const LIGHT = { background: '#ffffff', foreground: '#1a2230', cursor: '#0d9488', selectionBackground: '#0d948833' };

  $effect(() => {
    // Read the setting first so the effect always tracks it, even before the terminal exists.
    const theme = settings.resolved === 'dark' ? DARK : LIGHT;
    if (term) term.options.theme = theme;
  });

  $effect(() => {
    if (active && term) {
      // Hidden tabs are display:none, so re-fit once visible.
      requestAnimationFrame(() => {
        fit.fit();
        term.focus();
      });
    }
  });

  function onEvent(e: UiEvent) {
    if (e.type === 'status') {
      tabsStore.setStatus(tab.id, e.state);
      reason = e.reason;
      if (e.state === 'disconnected') {
        tabsStore.setSession(tab.id, null);
        term.write(`\r\n\x1b[31m[Disconnected${e.reason ? ': ' + e.reason : ''}]\x1b[0m\r\n`);
      }
    } else if (e.type === 'hostkey_prompt') {
      hostKey = e;
      acknowledged = false;
      remember = true;
      tabsStore.activeId = tab.id;
    } else if (e.type === 'kbd_prompt') {
      kbd = e;
      kbdAnswers = e.prompts.map(() => '');
      tabsStore.activeId = tab.id;
    }
  }

  async function connect() {
    error = null;
    reason = null;
    tabsStore.setStatus(tab.id, 'connecting');
    tabsStore.setSession(tab.id, null);
    sid = null;
    try {
      sid = await openSession(
        { ...$state.snapshot(current), cols: term.cols, rows: term.rows },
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
      tabsStore.setStatus(tab.id, 'connected');
      tabsStore.setSession(tab.id, sid);
      if (current.host_id) hostsStore.load(); // refresh last-connected time
      if (active) term.focus();
    } catch (e) {
      const err = e as AppError;
      if (err?.code === 'password_required') { secretNeeded = 'password'; tabsStore.activeId = tab.id; return; }
      if (err?.code === 'passphrase_required' || err?.code === 'bad_passphrase') {
        secretNeeded = 'passphrase';
        tabsStore.activeId = tab.id;
        if (err.code === 'bad_passphrase') error = err;
        return;
      }
      error = err ?? { code: 'unknown', message: String(e) };
      tabsStore.setStatus(tab.id, 'disconnected');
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
    error = null;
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
      fontFamily: 'JetBrains Mono, ui-monospace, monospace',
      fontSize: 14,
      cursorBlink: true,
      allowProposedApi: true,
      theme: settings.resolved === 'dark' ? DARK : LIGHT,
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
    // Keep app shortcuts out of the terminal: Ctrl+Shift+<key> and Ctrl+Tab are handled by the shell.
    term.attachCustomKeyEventHandler((ev) => !(ev.ctrlKey && (ev.shiftKey || ev.key === 'Tab') && /^(T|W|B|K|P|F|Tab)$/i.test(ev.key) && !ev.altKey && !['C', 'V'].includes(ev.key.toUpperCase())));
    ro = new ResizeObserver(() => active && fit.fit());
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
</script>

<div class="relative min-h-0 flex-1">
  <div class="h-full w-full p-2" bind:this={el}></div>

  {#if tab.status === 'disconnected' && !secretNeeded}
    <div class="absolute right-4 top-3 flex items-center gap-2 rounded-md border border-line bg-surface px-3 py-1.5 shadow-md" role="status">
      {#if error}
        <TriangleAlert size={15} class="text-danger" />
        <span class="max-w-[46ch] truncate text-sm" title={error.message}>{error.message}</span>
      {:else}
        <span class="text-sm text-muted">{reason ?? 'Disconnected'}</span>
      {/if}
      <button class="btn btn-primary" onclick={reconnect}><RotateCw size={13} /> Reconnect</button>
    </div>
  {/if}

  {#if hostKey}
    <Modal title={hostKey.is_changed ? 'Host key has changed' : 'Unknown host'} danger={hostKey.is_changed} width={540}>
      {#if hostKey.is_changed}
        <p class="m-0 font-semibold text-danger">WARNING: the identity of this server has changed.</p>
        <p class="m-0">
          <b>{hostKey.host}:{hostKey.port}</b> presented a different key than the one on record. Someone may be
          intercepting your connection (a man-in-the-middle attack), or the server was reinstalled.
        </p>
        <dl>
          <dt>Recorded</dt><dd>{hostKey.old_fingerprint}</dd>
          <dt>Presented now</dt><dd>{hostKey.fingerprint_sha256}</dd>
          <dt>Key type</dt><dd>{hostKey.key_type}</dd>
        </dl>
        <label class="flex items-start gap-2">
          <input type="checkbox" bind:checked={acknowledged} />
          <span>I understand the risk and have verified this change with the server's administrator.</span>
        </label>
        <p class="m-0 text-[12px] text-muted">The new key will not be saved. To trust it permanently, update your known_hosts file.</p>
        <div class="flex justify-end gap-2">
          <!-- svelte-ignore a11y_autofocus -->
          <button class="btn" autofocus onclick={() => answerHostKey(false)}>Cancel</button>
          <button class="btn btn-danger" disabled={!acknowledged} onclick={() => answerHostKey(true)}>Connect anyway (unsafe, this once)</button>
        </div>
      {:else}
        <p class="m-0">The authenticity of <b>{hostKey.host}:{hostKey.port}</b> can't be established. Verify the fingerprint with the server's owner.</p>
        <dl>
          <dt>Key type</dt><dd>{hostKey.key_type}</dd>
          <dt>SHA256</dt><dd>{hostKey.fingerprint_sha256}</dd>
        </dl>
        <label class="flex items-center gap-2"><input type="checkbox" bind:checked={remember} /> Remember this host (add to known_hosts)</label>
        <div class="flex justify-end gap-2">
          <!-- svelte-ignore a11y_autofocus -->
          <button class="btn" autofocus onclick={() => answerHostKey(false)}>Cancel</button>
          <button class="btn btn-primary" onclick={() => answerHostKey(true)}>Accept and continue</button>
        </div>
      {/if}
    </Modal>
  {/if}

  {#if kbd}
    <Modal title={kbd.name || 'Authentication required'} width={440}>
      <form class="grid gap-3" onsubmit={(e) => { e.preventDefault(); answerKbd(true); }}>
        {#if kbd.instructions}<p class="m-0 text-muted">{kbd.instructions}</p>{/if}
        {#each kbd.prompts as p, i}
          <label class="label">{p.text}
            <!-- svelte-ignore a11y_autofocus -->
            <input class="input" type={p.echo ? 'text' : 'password'} bind:value={kbdAnswers[i]} autocomplete="off" autofocus={i === 0} />
          </label>
        {/each}
        <div class="flex justify-end gap-2">
          <button type="button" class="btn" onclick={() => answerKbd(false)}>Cancel</button>
          <button class="btn btn-primary">Submit</button>
        </div>
      </form>
    </Modal>
  {/if}

  {#if secretNeeded}
    <Modal title={secretNeeded === 'password' ? 'Password required' : 'Key passphrase required'} width={420}>
      <form class="grid gap-3" onsubmit={(e) => { e.preventDefault(); submitSecret(); }}>
        {#if error}<p class="m-0 text-danger" role="alert">{error.message}</p>{/if}
        <label class="label">
          {secretNeeded === 'password' ? `Password for ${current.username}@${current.host}` : 'Passphrase for the private key'}
          <!-- svelte-ignore a11y_autofocus -->
          <input class="input" type="password" bind:value={secretValue} autofocus autocomplete="off" />
        </label>
        {#if current.host_id}
          <label class="flex items-center gap-2"><input type="checkbox" bind:checked={saveSecret} /> Save in keyring</label>
        {/if}
        <div class="flex justify-end gap-2">
          <button type="button" class="btn" onclick={() => { secretNeeded = null; error = null; tabsStore.setStatus(tab.id, 'disconnected'); }}>Cancel</button>
          <button class="btn btn-primary">Connect</button>
        </div>
      </form>
    </Modal>
  {/if}
</div>

<style>
  dl { display: grid; grid-template-columns: max-content 1fr; gap: 4px 12px; margin: 0; }
  dt { color: var(--muted); }
  dd { margin: 0; font-family: ui-monospace, monospace; word-break: break-all; }
</style>

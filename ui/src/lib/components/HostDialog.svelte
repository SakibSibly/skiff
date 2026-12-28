<script lang="ts">
  import Modal from './Modal.svelte';
  import { createHost, updateHost, type Host, type HostInput, type Group, type AuthKind } from '../api/hosts';
  import { secretSet, secretDelete, secretExists, secretGet } from '../api/session';
  import { onMount } from 'svelte';
  import { OS_LIST } from '../theme/os-icons';

  let {
    host = null,
    groups,
    defaults = {},
    onsaved,
    oncancel,
  }: {
    host?: Host | null;
    groups: Group[];
    defaults?: Partial<HostInput>;
    onsaved: (h: Host) => void;
    oncancel: () => void;
  } = $props();

  /* svelte-ignore state_referenced_locally */
  let f = $state({
    label: host?.label ?? defaults.label ?? '',
    hostname: host?.hostname ?? defaults.hostname ?? '',
    port: host?.port ?? defaults.port ?? 22,
    username: host?.username ?? defaults.username ?? '',
    auth_method: (host?.auth_method ?? defaults.auth_method ?? 'password') as AuthKind,
    identity_file: host?.identity_file ?? defaults.identity_file ?? '~/.ssh/id_ed25519',
    group_id: host?.group_id ?? defaults.group_id ?? '',
    tags: (host?.tags ?? defaults.tags ?? []).join(', '),
    color: host?.color ?? '',
    os: host?.os ?? defaults.os ?? '',
    notes: host?.notes ?? '',
  });
  let secret = $state(''); // password or key passphrase to store in the keyring
  let hasSecret = $state(false);
  let showSecret = $state(true);
  let clearSecret = $state(false);
  let touched = $state(false);
  let saving = $state(false);
  let serverError = $state('');

  const secretKind = $derived(f.auth_method === 'password' ? 'password' : 'passphrase');
  const COLORS = ['', '#ef4444', '#f59e0b', '#10b981', '#06b6d4', '#6366f1', '#d946ef'];

  const errors = $derived({
    label: f.label.trim() ? '' : 'Required',
    hostname: !f.hostname.trim() ? 'Required' : /[\s/@]/.test(f.hostname.trim()) ? 'Invalid hostname' : '',
    port: Number.isInteger(+f.port) && +f.port >= 1 && +f.port <= 65535 ? '' : 'Port must be 1–65535',
    username: f.username.trim() ? '' : 'Required',
    identity_file: f.auth_method === 'key' && !f.identity_file.trim() ? 'Required for key auth' : '',
  });
  const valid = $derived(!Object.values(errors).some(Boolean));

  onMount(async () => {
    if (host) {
      hasSecret = await secretExists(host.id, secretKind).catch(() => false);
      if (hasSecret) secret = (await secretGet(host.id, secretKind).catch(() => null)) ?? '';
    }
  });

  async function save(e: Event) {
    e.preventDefault();
    touched = true;
    if (!valid) return;
    saving = true;
    serverError = '';
    const input: HostInput = {
      label: f.label,
      hostname: f.hostname,
      port: +f.port,
      username: f.username,
      auth_method: f.auth_method,
      identity_file: f.auth_method === 'key' ? f.identity_file : null,
      group_id: f.group_id || null,
      proxy_jump: host?.proxy_jump ?? null,
      notes: f.notes || null,
      color: f.color || null,
      os: f.os || null,
      tags: f.tags
        .split(',')
        .map((t) => t.trim())
        .filter(Boolean),
    };
    try {
      const saved = host ? await updateHost(host.id, input) : await createHost(input);
      if (f.auth_method !== 'agent') {
        if (secret) await secretSet(saved.id, secretKind, secret);
        else if (clearSecret) await secretDelete(saved.id, secretKind);
      }
      onsaved(saved);
    } catch (err) {
      serverError = (err as { message?: string })?.message ?? String(err);
      saving = false;
    }
  }
</script>

<Modal title={host ? 'Edit host' : 'New host'} onclose={oncancel} width={520}>
  <form class="grid gap-3" onsubmit={save} novalidate>
    <label class="label">
      Label
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="input"
        bind:value={f.label}
        autofocus
        placeholder="Production web"
        aria-invalid={touched && !!errors.label}
      />
      {#if touched && errors.label}<span class="err">{errors.label}</span>{/if}
    </label>
    <div class="grid grid-cols-[1fr_96px] gap-3">
      <label class="label">
        Hostname or IP
        <input
          class="input"
          bind:value={f.hostname}
          placeholder="example.com"
          aria-invalid={touched && !!errors.hostname}
        />
        {#if touched && errors.hostname}<span class="err">{errors.hostname}</span>{/if}
      </label>
      <label class="label">
        Port
        <input class="input" type="number" min="1" max="65535" bind:value={f.port} />
        {#if touched && errors.port}<span class="err">{errors.port}</span>{/if}
      </label>
    </div>
    <label class="label">
      Username
      <input class="input" bind:value={f.username} autocomplete="off" aria-invalid={touched && !!errors.username} />
      {#if touched && errors.username}<span class="err">{errors.username}</span>{/if}
    </label>
    <div class="grid grid-cols-2 gap-3">
      <label class="label">
        Authentication
        <select class="input" bind:value={f.auth_method}>
          <option value="password">Password</option>
          <option value="key">Private key</option>
          <option value="agent">SSH agent</option>
        </select>
      </label>
      <label class="label">
        Group
        <select class="input" bind:value={f.group_id}>
          <option value="">No group</option>
          {#each groups as g (g.id)}<option value={g.id}>{g.name}</option>{/each}
        </select>
      </label>
      <label class="label">
        Operating system (icon)
        <select class="input" bind:value={f.os}>
          <option value="">Auto-detect on connect</option>
          {#each OS_LIST as o (o.id)}<option value={o.id}>{o.label}</option>{/each}
        </select>
      </label>
    </div>
    {#if f.auth_method === 'key'}
      <label class="label">
        Identity file
        <input
          class="input"
          bind:value={f.identity_file}
          placeholder="~/.ssh/id_ed25519"
          aria-invalid={touched && !!errors.identity_file}
        />
        {#if touched && errors.identity_file}<span class="err">{errors.identity_file}</span>{/if}
      </label>
    {/if}
    {#if f.auth_method !== 'agent'}
      <label class="label">
        {f.auth_method === 'password' ? 'Password' : 'Key passphrase'} (saved in the system keyring, optional)
        <input
          class="input"
          type={showSecret ? 'text' : 'password'}
          bind:value={secret}
          autocomplete="new-password"
          placeholder={hasSecret ? '•••••••• stored — type to replace' : 'Leave empty to be asked on connect'}
        />
      </label>
      <label class="flex items-center gap-2 text-fg">
        <input type="checkbox" bind:checked={showSecret} /> Show {secretKind}
      </label>
      {#if hasSecret}
        <label class="flex items-center gap-2 text-fg">
          <input type="checkbox" bind:checked={clearSecret} /> Remove the stored {secretKind}
        </label>
      {/if}
    {/if}
    <label class="label">
      Tags (comma separated)
      <input class="input" bind:value={f.tags} placeholder="prod, web" />
    </label>
    <div class="label">
      Color
      <div class="flex gap-2" role="radiogroup" aria-label="Color">
        {#each COLORS as c (c)}
          <button
            type="button"
            class="swatch"
            class:sel={f.color === c}
            style:background={c || 'transparent'}
            role="radio"
            aria-checked={f.color === c}
            aria-label={c || 'None'}
            onclick={() => (f.color = c)}
          >
            {#if !c}<span aria-hidden="true">∅</span>{/if}
          </button>
        {/each}
      </div>
    </div>
    <label class="label">
      Notes
      <textarea class="input" rows="2" bind:value={f.notes}></textarea>
    </label>
    {#if serverError}<p class="err m-0" role="alert">{serverError}</p>{/if}
    <div class="flex justify-end gap-2">
      <button type="button" class="btn" onclick={oncancel}>Cancel</button>
      <button class="btn btn-primary" disabled={saving}>{host ? 'Save' : 'Add host'}</button>
    </div>
  </form>
</Modal>

<style>
  .err {
    color: var(--danger);
    font-size: 13px;
  }
  [aria-invalid='true'] {
    border-color: var(--danger);
  }
  .swatch {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 2px solid var(--line);
    cursor: pointer;
    display: grid;
    place-items: center;
    color: var(--muted);
    font-size: 13px;
    padding: 0;
  }
  .swatch.sel {
    border-color: var(--fg);
  }
</style>

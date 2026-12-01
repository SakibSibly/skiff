<script lang="ts">
  import Terminal from './lib/components/Terminal.svelte';
  import type { OpenParams } from './lib/api/session';

  type Params = Omit<OpenParams, 'cols' | 'rows'>;

  let host = $state('');
  let port = $state(22);
  let username = $state('');
  let authKind = $state<'password' | 'key' | 'agent'>('password');
  let identity = $state('~/.ssh/id_ed25519');
  let active = $state<Params | null>(null);

  // Interim (until M2 host store): stable per-endpoint id so keyring entries can be reused.
  function hostIdFor(key: string): string {
    try {
      const map = JSON.parse(localStorage.getItem('skiff.hostids') ?? '{}');
      map[key] ??= crypto.randomUUID();
      localStorage.setItem('skiff.hostids', JSON.stringify(map));
      return map[key];
    } catch {
      return crypto.randomUUID();
    }
  }

  function connect() {
    const auth: Params['auth'] =
      authKind === 'password' ? { kind: 'password' }
      : authKind === 'key' ? { kind: 'key', identity_file: identity }
      : { kind: 'agent' };
    active = { host, port, username, auth, host_id: hostIdFor(`${username}@${host}:${port}`), save_secret: false };
  }
</script>

{#if active}
  <Terminal params={active} onexit={() => (active = null)} />
{:else}
  <form class="login" onsubmit={(e) => { e.preventDefault(); connect(); }}>
    <h1>Skiff</h1>
    <label>Host <input bind:value={host} required placeholder="example.com" /></label>
    <label>Port <input type="number" bind:value={port} min="1" max="65535" required /></label>
    <label>User <input bind:value={username} required /></label>
    <label>Authentication
      <select bind:value={authKind}>
        <option value="password">Password</option>
        <option value="key">Private key</option>
        <option value="agent">SSH agent</option>
      </select>
    </label>
    {#if authKind === 'key'}
      <label>Identity file <input bind:value={identity} required /></label>
    {/if}
    <button>Connect</button>
  </form>
{/if}

<style>
  .login { max-width: 320px; margin: 8vh auto; display: grid; gap: 12px; }
  label { display: grid; gap: 4px; color: var(--muted); }
  input, select { padding: 8px; border-radius: var(--radius); border: 1px solid var(--border); background: #1b2030; color: var(--fg); }
  button { padding: 10px; border: 0; border-radius: var(--radius); background: var(--accent); color: #07201c; font-weight: 600; cursor: pointer; }
  :focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
</style>

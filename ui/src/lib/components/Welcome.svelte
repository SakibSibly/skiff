<script lang="ts">
  import { Plus, FileDown, Keyboard } from '@lucide/svelte';
  let { hasHosts, onadd, onimport }: { hasHosts: boolean; onadd: () => void; onimport: () => void } = $props();
</script>

<div class="grid h-full place-items-center p-8">
  <div class="grid max-w-md gap-5 text-center">
    <svg width="56" height="56" viewBox="0 0 512 512" class="mx-auto" aria-hidden="true">
      <rect width="512" height="512" rx="112" fill="var(--surface-2)" />
      <path d="M96 330c60 40 260 40 320 0l-36 60c-60 28-188 28-248 0z" fill="var(--accent)" />
      <path
        d="M256 96v200M256 96l120 150H256"
        fill="none"
        stroke="var(--fg)"
        stroke-width="28"
        stroke-linejoin="round"
        stroke-linecap="round"
      />
    </svg>
    <h1 class="m-0 text-xl font-semibold">{hasHosts ? 'Pick a host to connect' : 'Welcome to Skiff'}</h1>
    <p class="m-0 text-muted">
      {hasHosts
        ? 'Double-click a host in the sidebar, or type user@host in the search box and press Enter.'
        : 'A fast, local-first SSH client. Nothing leaves this machine except the connections you open.'}
    </p>
    <div class="flex justify-center gap-2">
      <button class="btn btn-primary" onclick={onadd}><Plus size={15} /> Add host</button>
      <button class="btn" onclick={onimport}><FileDown size={15} /> Import from ~/.ssh/config</button>
    </div>
    <p class="m-0 flex items-center justify-center gap-2 text-[13px] text-muted">
      <Keyboard size={14} /> Ctrl+K search · Ctrl+Shift+P commands · Ctrl+Shift+T new host · Ctrl+Shift+W close tab · Ctrl+Shift+F
      files · Ctrl+B sidebar · Ctrl+= / Ctrl+- zoom
    </p>
  </div>
</div>

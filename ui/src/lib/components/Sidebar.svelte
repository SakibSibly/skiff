<script lang="ts">
  import {
    Search,
    Plus,
    FolderPlus,
    FileDown,
    ChevronRight,
    Pencil,
    Copy,
    Trash2,
    Folder,
    Terminal as TermIcon,
    Zap,
  } from '@lucide/svelte';
  import { hostsStore } from '../stores/hosts.svelte';
  import { parseQuickConnect } from '../util/quick';
  import type { Host, Group } from '../api/hosts';

  let {
    onconnect,
    onquick,
    onadd,
    onedit,
    onduplicate,
    ondelete,
    onaddgroup,
    onrenamegroup,
    ondeletegroup,
    onimport,
    searchEl = $bindable(),
  }: {
    onconnect: (h: Host) => void;
    onquick: (t: { username: string; host: string; port: number }) => void;
    onadd: () => void;
    onedit: (h: Host) => void;
    onduplicate: (h: Host) => void;
    ondelete: (h: Host) => void;
    onaddgroup: (parent: Group | null) => void;
    onrenamegroup: (g: Group) => void;
    ondeletegroup: (g: Group) => void;
    onimport: () => void;
    searchEl?: HTMLInputElement;
  } = $props();

  let collapsed = $state<Record<string, boolean>>({});
  let selected = $state(0);

  const quick = $derived(parseQuickConnect(hostsStore.query));
  const searching = $derived(hostsStore.query.trim().length > 0);

  // Flat, ordered list of hosts currently visible (used for keyboard navigation while searching).
  const flat = $derived(hostsStore.filtered);

  function groupHosts(gid: string | null) {
    return hostsStore.filtered.filter((h) => (h.group_id ?? null) === gid);
  }
  function hasVisible(g: Group): boolean {
    return groupHosts(g.id).length > 0 || hostsStore.childrenOf(g.id).some(hasVisible);
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (searching && flat.length && !(quick && e.shiftKey)) onconnect(flat[Math.min(selected, flat.length - 1)]);
      else if (quick) onquick(quick);
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      selected = Math.min(selected + 1, flat.length - 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      selected = Math.max(selected - 1, 0);
    } else if (e.key === 'Escape') {
      hostsStore.query = '';
      searchEl?.blur();
    }
  }

  function ago(ts: number | null) {
    if (!ts) return '';
    const s = Math.max(0, Date.now() / 1000 - ts);
    if (s < 90) return 'just now';
    if (s < 5400) return `${Math.round(s / 60)}m ago`;
    if (s < 129600) return `${Math.round(s / 3600)}h ago`;
    return `${Math.round(s / 86400)}d ago`;
  }
</script>

{#snippet hostRow(h: Host, idx: number)}
  <div
    class="row group"
    class:sel={searching && idx === selected}
    role="button"
    tabindex="0"
    ondblclick={() => onconnect(h)}
    onkeydown={(e) => e.key === 'Enter' && onconnect(h)}
    title="Double-click to connect"
  >
    <span class="dot" style:background={h.color || 'var(--muted)'}></span>
    <div class="min-w-0 flex-1">
      <div class="truncate font-medium">{h.label}</div>
      <div class="truncate text-[12px] text-muted">
        {h.username}@{h.hostname}{h.port !== 22 ? ':' + h.port : ''}{h.last_connected_at
          ? ' · ' + ago(h.last_connected_at)
          : ''}
      </div>
      {#if h.tags.length}
        <div class="mt-0.5 flex flex-wrap gap-1">
          {#each h.tags as t (t)}<span class="tag">{t}</span>{/each}
        </div>
      {/if}
    </div>
    <div class="actions">
      <button class="icon-btn" aria-label="Connect to {h.label}" title="Connect" onclick={() => onconnect(h)}>
        <TermIcon size={14} />
      </button>
      <button class="icon-btn" aria-label="Edit {h.label}" title="Edit" onclick={() => onedit(h)}>
        <Pencil size={14} />
      </button>
      <button class="icon-btn" aria-label="Duplicate {h.label}" title="Duplicate" onclick={() => onduplicate(h)}>
        <Copy size={14} />
      </button>
      <button class="icon-btn" aria-label="Delete {h.label}" title="Delete" onclick={() => ondelete(h)}>
        <Trash2 size={14} />
      </button>
    </div>
  </div>
{/snippet}

{#snippet groupNode(g: Group, depth: number)}
  {#if !searching || hasVisible(g)}
    <div style:padding-left="{depth * 12}px">
      <div class="grow-row group">
        <button class="grp" onclick={() => (collapsed[g.id] = !collapsed[g.id])} aria-expanded={!collapsed[g.id]}>
          <ChevronRight size={14} class="chev {collapsed[g.id] ? '' : 'open'}" />
          <Folder size={14} />
          <span class="truncate">{g.name}</span>
          <span class="text-muted text-[11px]">{groupHosts(g.id).length}</span>
        </button>
        <div class="actions">
          <button
            class="icon-btn"
            aria-label="Add subgroup to {g.name}"
            title="Add subgroup"
            onclick={() => onaddgroup(g)}
          >
            <FolderPlus size={14} />
          </button>
          <button class="icon-btn" aria-label="Rename {g.name}" title="Rename" onclick={() => onrenamegroup(g)}>
            <Pencil size={14} />
          </button>
          <button
            class="icon-btn"
            aria-label="Delete group {g.name}"
            title="Delete group"
            onclick={() => ondeletegroup(g)}
          >
            <Trash2 size={14} />
          </button>
        </div>
      </div>
      {#if !collapsed[g.id] || searching}
        {#each hostsStore.childrenOf(g.id) as child (child.id)}{@render groupNode(child, depth + 1)}{/each}
        {#each groupHosts(g.id) as h (h.id)}{@render hostRow(h, flat.indexOf(h))}{/each}
      {/if}
    </div>
  {/if}
{/snippet}

<aside class="flex h-full w-[300px] min-w-[240px] flex-col border-r border-line bg-surface" aria-label="Hosts">
  <div class="grid gap-2 p-3">
    <div class="relative">
      <Search size={14} class="absolute left-2.5 top-1/2 -translate-y-1/2 text-muted" />
      <input
        bind:this={searchEl}
        class="input"
        style="padding-left: 30px"
        placeholder="Search hosts or user@host…  (Ctrl+K)"
        aria-label="Search hosts or quick connect"
        bind:value={hostsStore.query}
        oninput={() => (selected = 0)}
        onkeydown={onkey}
      />
    </div>
    {#if quick}
      <button class="btn quick" onclick={() => onquick(quick)}>
        <Zap size={14} /> Connect to {quick.username}@{quick.host}{quick.port !== 22 ? ':' + quick.port : ''}
        <kbd>↵</kbd>
      </button>
    {/if}
    <div class="flex gap-1.5">
      <button class="btn btn-primary flex-1" onclick={onadd}><Plus size={14} /> Host</button>
      <button class="btn" onclick={() => onaddgroup(null)} title="New group" aria-label="New group">
        <FolderPlus size={14} />
      </button>
      <button class="btn" onclick={onimport} title="Import from ~/.ssh/config" aria-label="Import from ssh config">
        <FileDown size={14} />
      </button>
    </div>
  </div>

  <div class="flex-1 overflow-y-auto px-2 pb-3">
    {#if !searching && hostsStore.loaded && hostsStore.hosts.length === 0 && hostsStore.groups.length === 0}
      <div class="grid gap-2 px-4 py-8 text-center text-muted">
        <p class="m-0 font-medium text-fg">No hosts yet</p>
        <p class="m-0">
          Add a host, import from <code>~/.ssh/config</code>, or type <code>user@host</code> above and press Enter to connect
          right away.
        </p>
      </div>
    {:else if searching}
      {#if flat.length === 0 && !quick}
        <p class="px-3 py-6 text-center text-muted">No hosts match “{hostsStore.query}”.</p>
      {/if}
      {#each flat as h, i (h.id)}{@render hostRow(h, i)}{/each}
    {:else}
      {#each hostsStore.childrenOf(null) as g (g.id)}{@render groupNode(g, 0)}{/each}
      {#each groupHosts(null) as h (h.id)}{@render hostRow(h, flat.indexOf(h))}{/each}
    {/if}
  </div>
</aside>

<style>
  .row {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 7px 8px;
    border-radius: var(--radius-sm);
    cursor: default;
    transition: background var(--dur) ease-out;
  }
  .row:hover,
  .row.sel {
    background: var(--surface-2);
  }
  .row.sel {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    margin-top: 7px;
    flex: none;
  }
  .tag {
    font-size: 10.5px;
    padding: 0 6px;
    border-radius: 99px;
    background: var(--surface-2);
    color: var(--muted);
    border: 1px solid var(--line);
  }
  .actions {
    display: none;
    gap: 0;
    flex: none;
  }
  .group:hover .actions,
  .group:focus-within .actions {
    display: flex;
  }
  .grow-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-right: 4px;
    border-radius: var(--radius-sm);
  }
  .grow-row:hover {
    background: var(--surface-2);
  }
  .grp {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: 1;
    min-width: 0;
    padding: 6px 8px;
    background: none;
    border: 0;
    color: var(--fg);
    font-weight: 600;
    cursor: pointer;
    text-align: left;
  }
  :global(.chev) {
    transition: transform var(--dur) ease-out;
  }
  :global(.chev.open) {
    transform: rotate(90deg);
  }
  .quick {
    justify-content: flex-start;
    border-style: dashed;
    color: var(--accent);
  }
  kbd {
    margin-left: auto;
    font-size: 11px;
    color: var(--muted);
  }
</style>

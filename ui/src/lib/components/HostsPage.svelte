<script lang="ts">
  import {
    Search,
    Plus,
    FolderPlus,
    FileDown,
    Folder,
    FolderOpen,
    ChevronRight,
    Pencil,
    Copy,
    Trash2,
    Terminal as TermIcon,
    Zap,
    Home,
    X,
  } from '@lucide/svelte';
  import { hostsStore } from '../stores/hosts.svelte';
  import { parseQuickConnect } from '../util/quick';
  import { canMoveGroup, groupPath } from '../util/groups';
  import { OS_BY_ID, OS_LIST } from '../theme/os-icons';
  import { moveGroup, setHostsGroup, type Host, type Group } from '../api/hosts';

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
    onerror,
    searchEl = $bindable(),
  }: {
    onconnect: (h: Host) => void;
    onquick: (t: { username: string; host: string; port: number }) => void;
    onadd: (groupId: string | null) => void;
    onedit: (h: Host) => void;
    onduplicate: (h: Host) => void;
    ondelete: (h: Host) => void;
    onaddgroup: (parent: Group | null) => void;
    onrenamegroup: (g: Group) => void;
    ondeletegroup: (g: Group) => void;
    onimport: () => void;
    onerror: (e: unknown) => void;
    searchEl?: HTMLInputElement;
  } = $props();

  // Which group is open (null = top level). Falls back to the top level if that group is deleted.
  let openId = $state<string | null>(null);
  const cur = $derived(openId && hostsStore.groups.some((g) => g.id === openId) ? openId : null);
  let selected = $state<string[]>([]);
  let focusIdx = $state(0);

  const quick = $derived(parseQuickConnect(hostsStore.query));
  const searching = $derived(hostsStore.query.trim().length > 0);
  const path = $derived(groupPath(hostsStore.groups, cur));
  const subgroups = $derived(hostsStore.childrenOf(cur));
  const visibleHosts = $derived(
    searching ? hostsStore.filtered : hostsStore.hosts.filter((h) => (h.group_id ?? null) === cur),
  );
  const empty = $derived(hostsStore.loaded && hostsStore.hosts.length === 0 && hostsStore.groups.length === 0);

  /** Hosts per group including everything nested below it, computed in one pass. */
  const totals = $derived.by(() => {
    const parent: Record<string, string | null> = {};
    for (const g of hostsStore.groups) parent[g.id] = g.parent_id;
    const n: Record<string, number> = {};
    for (const h of hostsStore.hosts) {
      let g = h.group_id;
      for (let depth = 0; g && depth < 64; depth++) {
        n[g] = (n[g] ?? 0) + 1;
        g = parent[g] ?? null;
      }
    }
    return n;
  });

  /** Every group with its full "A / B" path, for the Move-to menu. */
  const groupChoices = $derived(
    hostsStore.groups
      .map((g) => ({
        id: g.id,
        label: groupPath(hostsStore.groups, g.id)
          .map((x) => x.name)
          .join(' / '),
      }))
      .sort((a, b) => a.label.localeCompare(b.label)),
  );

  function pathLabel(id: string | null) {
    return id
      ? groupPath(hostsStore.groups, id)
          .map((g) => g.name)
          .join(' / ')
      : '';
  }

  function ago(ts: number | null) {
    if (!ts) return '';
    const s = Math.max(0, Date.now() / 1000 - ts);
    if (s < 90) return 'just now';
    if (s < 5400) return `${Math.round(s / 60)}m ago`;
    if (s < 129600) return `${Math.round(s / 3600)}h ago`;
    return `${Math.round(s / 86400)}d ago`;
  }

  /** Cheap, asset-free avatar colour: the host colour, else a stable hue from its label. */
  function avatar(h: Host) {
    if (h.color) return h.color;
    let x = 0;
    for (const c of h.label) x = (x * 31 + c.charCodeAt(0)) % 360;
    return `hsl(${x} 45% 42%)`;
  }

  function flash(msg: string) {
    window.dispatchEvent(new CustomEvent('skiff-hud', { detail: msg }));
  }

  // ---- search / keyboard ----
  function onsearchkey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (searching && visibleHosts.length && !(quick && e.shiftKey)) {
        onconnect(visibleHosts[Math.min(focusIdx, visibleHosts.length - 1)]);
      } else if (quick) onquick(quick);
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      focusIdx = Math.min(focusIdx + 1, visibleHosts.length - 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      focusIdx = Math.max(focusIdx - 1, 0);
    } else if (e.key === 'Escape') {
      hostsStore.query = '';
      searchEl?.blur();
    }
  }

  // Own double-click detection: the browser's dblclick can pair the click that ends a drag with the next click.
  let lastClick: { id: string; t: number } | null = null;
  function clickHost(e: MouseEvent, h: Host) {
    if (suppressClick) {
      lastClick = null;
      return;
    }
    const now = performance.now();
    if (lastClick?.id === h.id && now - lastClick.t < 450 && !e.ctrlKey && !e.metaKey) {
      lastClick = null;
      onconnect(h);
      return;
    }
    lastClick = { id: h.id, t: now };
    if (e.ctrlKey || e.metaKey) {
      selected = selected.includes(h.id) ? selected.filter((x) => x !== h.id) : [...selected, h.id];
    } else selected = [h.id];
  }

  // ---- drag and drop (pointer events: HTML5 DnD is unreliable with the webview's OS file-drop handling) ----
  type Drag = {
    kind: 'host' | 'group';
    ids: string[];
    label: string;
    sx: number;
    sy: number;
    x: number;
    y: number;
    moving: boolean;
    hover: string | null;
  };
  let drag = $state<Drag | null>(null);
  let suppressClick = false;

  function validDrop(d: Drag, key: string): boolean {
    if (key === 'root') {
      return d.kind === 'group'
        ? d.ids.some((id) => canMoveGroup(hostsStore.groups, id, null))
        : d.ids.some((id) => hostsStore.byId(id)?.group_id != null);
    }
    const gid = key.slice(2);
    return d.kind === 'group'
      ? d.ids.every((id) => canMoveGroup(hostsStore.groups, id, gid))
      : d.ids.some((id) => (hostsStore.byId(id)?.group_id ?? null) !== gid);
  }

  function down(e: PointerEvent, kind: 'host' | 'group', id: string, label: string) {
    if (e.button !== 0 || (e.target as HTMLElement).closest('.actions')) return;
    const ids = kind === 'host' && selected.includes(id) ? [...selected] : [id];
    drag = {
      kind,
      ids,
      label: ids.length > 1 ? `${ids.length} hosts` : label,
      sx: e.clientX,
      sy: e.clientY,
      x: e.clientX,
      y: e.clientY,
      moving: false,
      hover: null,
    };
    try {
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    } catch {
      /* no active pointer to capture (synthetic events); window listeners still work */
    }
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up, { once: true });
    window.addEventListener('pointercancel', cancel, { once: true });
    window.addEventListener('keydown', escape);
  }
  function move(e: PointerEvent) {
    if (!drag) return;
    drag.x = e.clientX;
    drag.y = e.clientY;
    if (!drag.moving && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) < 6) return;
    drag.moving = true;
    const key = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('[data-drop]')?.dataset.drop;
    drag.hover = key && validDrop(drag, key) ? key : null;
  }
  function escape(e: KeyboardEvent) {
    if (e.key === 'Escape') cancel();
  }
  function end() {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', cancel);
    window.removeEventListener('keydown', escape);
  }
  function cancel() {
    end();
    if (drag?.moving) {
      suppressClick = true;
      setTimeout(() => (suppressClick = false), 0);
    }
    drag = null;
  }
  async function up(e: PointerEvent) {
    const d = drag;
    end();
    drag = null;
    if (!d?.moving) return;
    // Re-evaluate under the release point: the last pointermove may not have landed on the target.
    const key = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('[data-drop]')?.dataset.drop;
    d.hover = key && validDrop(d, key) ? key : null;
    suppressClick = true;
    setTimeout(() => (suppressClick = false), 0);
    if (d.hover === null) return;
    const gid = d.hover === 'root' ? null : d.hover.slice(2);
    try {
      if (d.kind === 'host') {
        await setHostsGroup(d.ids, gid);
        selected = [];
      } else {
        const g = hostsStore.groups.find((x) => x.id === d.ids[0]);
        await moveGroup(d.ids[0], gid, g?.sort_order ?? 0);
      }
      await hostsStore.load();
      flash(`Moved ${d.label} to ${gid ? pathLabel(gid) : 'the top level'}`);
    } catch (e) {
      onerror(e);
    }
  }

  async function moveSelected(gid: string) {
    try {
      await setHostsGroup(selected, gid || null);
      flash(
        `Moved ${selected.length} host${selected.length === 1 ? '' : 's'} to ${gid ? pathLabel(gid) : 'the top level'}`,
      );
      selected = [];
      await hostsStore.load();
    } catch (e) {
      onerror(e);
    }
  }
</script>

{#snippet crumb(key: string, label: string, target: string | null, last: boolean)}
  <button
    class="crumb"
    class:last
    class:drop={drag?.moving && drag.hover === key}
    data-drop={key}
    onclick={() => (openId = target)}
    aria-current={last ? 'page' : undefined}
  >
    {#if target === null}<Home size={14} />{/if}{label}
  </button>
{/snippet}

{#snippet hostCard(h: Host, idx: number)}
  <div
    class="card host group"
    class:sel={selected.includes(h.id)}
    class:kb={searching && idx === focusIdx}
    class:ghosted={drag?.moving && drag.kind === 'host' && drag.ids.includes(h.id)}
    role="button"
    tabindex="0"
    aria-pressed={selected.includes(h.id)}
    onpointerdown={(e) => down(e, 'host', h.id, h.label)}
    onclick={(e) => clickHost(e, h)}
    onkeydown={(e) => e.key === 'Enter' && onconnect(h)}
    title="Double-click to connect · Ctrl+click to select several · drag onto a group"
  >
    {#if h.os && OS_BY_ID[h.os]}
      {@const o = OS_BY_ID[h.os]}
      <span class="avatar" style:background={o.color} style:color={o.fg} title={o.label}>
        <svg width="22" height="22" fill="currentColor" aria-hidden="true"><use href="#os-{o.id}" /></svg>
      </span>
    {:else}
      <span class="avatar" style:background={avatar(h)} aria-hidden="true">
        {h.label.trim().charAt(0).toUpperCase()}
      </span>
    {/if}
    <div class="min-w-0 flex-1">
      <div class="truncate font-medium">{h.label}</div>
      <div class="truncate text-[13px] text-muted">
        {h.username}@{h.hostname}{h.port !== 22 ? ':' + h.port : ''}
      </div>
      {#if searching && h.group_id}
        <div class="truncate text-[13px] text-muted"><Folder size={11} class="inline" /> {pathLabel(h.group_id)}</div>
      {/if}
      {#if h.tags.length || h.last_connected_at}
        <div class="mt-1 flex flex-wrap items-center gap-1">
          {#each h.tags.slice(0, 4) as t (t)}<span class="tag">{t}</span>{/each}
          {#if h.last_connected_at}<span class="text-[12px] text-muted">{ago(h.last_connected_at)}</span>{/if}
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

<!-- One shared sprite: cards reference an icon with <use>, so each card adds a single tiny element. -->
<svg width="0" height="0" style="position: absolute" aria-hidden="true">
  {#each OS_LIST as o (o.id)}
    <symbol id="os-{o.id}" viewBox="0 0 24 24"><path d={o.path} /></symbol>
  {/each}
</svg>

<div class="relative flex h-full select-none flex-col" aria-label="Hosts">
  <div class="flex flex-wrap items-center gap-2 border-b border-line bg-surface px-4 py-3">
    <div class="relative min-w-[260px] flex-1">
      <Search size={15} class="absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
      <input
        bind:this={searchEl}
        class="input select-text"
        style="padding-left: 34px"
        placeholder="Find a host, or type user@hostname and press Enter…  (Ctrl+K)"
        aria-label="Search hosts or quick connect"
        bind:value={hostsStore.query}
        oninput={() => (focusIdx = 0)}
        onkeydown={onsearchkey}
      />
    </div>
    {#if quick}
      <button class="btn quick" onclick={() => onquick(quick)}>
        <Zap size={14} /> Connect to {quick.username}@{quick.host}{quick.port !== 22 ? ':' + quick.port : ''}
      </button>
    {/if}
    <button class="btn btn-primary" onclick={() => onadd(cur)}><Plus size={15} /> New host</button>
    <button class="btn" onclick={() => onaddgroup(cur ? (hostsStore.groups.find((g) => g.id === cur) ?? null) : null)}>
      <FolderPlus size={15} /> New group
    </button>
    <button class="btn" onclick={onimport} title="Import from ~/.ssh/config" aria-label="Import from ssh config">
      <FileDown size={15} />
    </button>
  </div>

  {#if !searching && !empty}
    <nav class="flex flex-wrap items-center gap-1 px-4 pt-3 text-[14px]" aria-label="Group path">
      {@render crumb('root', 'All hosts', null, path.length === 0)}
      {#each path as g, i (g.id)}
        <ChevronRight size={14} class="text-muted" />
        {@render crumb('g:' + g.id, g.name, g.id, i === path.length - 1)}
      {/each}
    </nav>
  {/if}

  {#if selected.length > 0}
    <div
      class="absolute bottom-4 left-1/2 z-10 flex -translate-x-1/2 items-center gap-3 rounded-lg border border-line bg-surface px-4 py-2 text-[14px] shadow-md"
      role="status"
    >
      <span>{selected.length} selected</span>
      <label class="flex items-center gap-2 text-muted">
        Move to
        <select
          class="input !w-auto !py-0.5"
          aria-label="Move selected hosts to group"
          onchange={(e) => {
            moveSelected(e.currentTarget.value);
            e.currentTarget.value = '__';
          }}
        >
          <option value="__" selected disabled>Choose…</option>
          <option value="">Top level (no group)</option>
          {#each groupChoices as c (c.id)}<option value={c.id}>{c.label}</option>{/each}
        </select>
      </label>
      <button class="icon-btn ml-auto" aria-label="Clear selection" onclick={() => (selected = [])}>
        <X size={14} />
      </button>
    </div>
  {/if}

  <div
    class="min-h-0 flex-1 overflow-y-auto px-4 pb-6"
    onclick={(e) => e.target === e.currentTarget && (selected = [])}
    role="presentation"
  >
    {#if empty}
      <div class="mx-auto grid max-w-md gap-5 py-16 text-center">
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
        <h1 class="m-0 text-xl font-semibold">Welcome to Skiff</h1>
        <p class="m-0 text-muted">
          A fast, local-first SSH client. Nothing leaves this machine except the connections you open. Add a host,
          import <code>~/.ssh/config</code>, or type <code>user@host</code> above and press Enter.
        </p>
        <div class="flex justify-center gap-2">
          <button class="btn btn-primary" onclick={() => onadd(null)}><Plus size={15} /> Add host</button>
          <button class="btn" onclick={onimport}><FileDown size={15} /> Import from ~/.ssh/config</button>
        </div>
      </div>
    {:else}
      {#if !searching && subgroups.length}
        <h2 class="section">Groups</h2>
        <div class="grid-cards">
          {#each subgroups as g (g.id)}
            <div
              class="card group"
              class:drop={drag?.moving && drag.hover === 'g:' + g.id}
              class:ghosted={drag?.moving && drag.kind === 'group' && drag.ids[0] === g.id}
              data-drop={'g:' + g.id}
              role="button"
              tabindex="0"
              onpointerdown={(e) => down(e, 'group', g.id, g.name)}
              onclick={() => !suppressClick && (openId = g.id)}
              onkeydown={(e) => e.key === 'Enter' && (openId = g.id)}
              title="Open · drop hosts or groups here"
            >
              <span class="avatar folder" aria-hidden="true">
                {#if drag?.moving && drag.hover === 'g:' + g.id}<FolderOpen size={20} />{:else}<Folder size={20} />{/if}
              </span>
              <div class="min-w-0 flex-1">
                <div class="truncate font-medium">{g.name}</div>
                <div class="text-[13px] text-muted">
                  {totals[g.id] ?? 0} host{(totals[g.id] ?? 0) === 1 ? '' : 's'}
                </div>
              </div>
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
          {/each}
        </div>
      {/if}

      {#if visibleHosts.length}
        <h2 class="section">{searching ? 'Results' : 'Hosts'}</h2>
        <div class="grid-cards">
          {#each visibleHosts as h, i (h.id)}{@render hostCard(h, i)}{/each}
        </div>
      {:else if searching && !quick}
        <p class="py-10 text-center text-muted">No hosts match “{hostsStore.query}”.</p>
      {:else if !searching && !subgroups.length}
        <p class="py-10 text-center text-muted">
          {cur ? 'This group is empty. Drag hosts here, or add a new one.' : 'No hosts at the top level.'}
        </p>
      {/if}
    {/if}
  </div>
</div>

{#if drag?.moving}
  <div class="ghost" style:left="{drag.x + 14}px" style:top="{drag.y + 14}px" aria-hidden="true">
    {drag.label}
  </div>
{/if}

<style>
  .section {
    margin: 18px 0 8px;
    font-size: 13px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .grid-cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 8px;
  }
  .card {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    cursor: default;
    user-select: none;
    touch-action: none;
    /* Skip layout and paint for off-screen cards: keeps hundreds of hosts cheap. */
    content-visibility: auto;
    contain-intrinsic-size: auto 72px;
    transition:
      background var(--dur) ease-out,
      border-color var(--dur) ease-out;
  }
  .card:hover {
    background: var(--surface-2);
  }
  .card.sel {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .card.kb {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .card.drop,
  .crumb.drop {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 16%, var(--surface));
    outline: 2px dashed var(--accent);
    outline-offset: -2px;
  }
  .card.ghosted {
    opacity: 0.45;
  }
  .avatar {
    flex: none;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 9px;
    color: #fff;
    font-weight: 600;
    font-size: 16px;
  }
  .avatar.folder {
    background: var(--surface-2);
    color: var(--accent);
  }
  .tag {
    font-size: 12px;
    padding: 0 6px;
    border-radius: 99px;
    background: var(--surface-2);
    color: var(--muted);
    border: 1px solid var(--line);
  }
  /* Hover tools are overlaid, never part of the layout: showing them must not change the card's size
     (that made the text re-wrap, resized every card in the row and flickered). */
  .actions {
    position: absolute;
    top: 6px;
    right: 6px;
    display: flex;
    padding-left: 14px;
    opacity: 0;
    pointer-events: none;
    background: linear-gradient(to right, transparent, var(--surface-2) 14px);
    border-radius: var(--radius-sm);
  }
  .group:hover .actions,
  .group:focus-within .actions {
    opacity: 1;
    pointer-events: auto;
  }
  .crumb {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .crumb:hover {
    background: var(--surface-2);
    color: var(--fg);
  }
  .crumb.last {
    color: var(--fg);
    font-weight: 600;
  }
  .quick {
    border-style: dashed;
    color: var(--accent);
  }
  .ghost {
    position: fixed;
    z-index: 90;
    pointer-events: none;
    padding: 4px 10px;
    border-radius: 99px;
    background: var(--accent);
    color: var(--accent-fg);
    font-size: 14px;
    font-weight: 600;
    box-shadow: var(--shadow);
  }
</style>

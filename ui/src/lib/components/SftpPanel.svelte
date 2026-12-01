<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import {
    Folder,
    File as FileIcon,
    Link,
    ArrowUp,
    RefreshCw,
    FolderPlus,
    Upload,
    FolderUp,
    Download,
    X,
    ChevronUp,
    ChevronDown,
    Eye,
    EyeOff,
  } from '@lucide/svelte';
  import Modal from './Modal.svelte';
  import ContextMenu, { type MenuItem } from './ContextMenu.svelte';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import PromptDialog from './PromptDialog.svelte';
  import ChmodDialog from './ChmodDialog.svelte';
  import * as api from '../api/sftp';
  import type { Entry, TransferEvent, TransferInfo } from '../api/sftp';
  import { tabsStore, type Tab } from '../stores/tabs.svelte';
  import { settings } from '../stores/settings.svelte';
  import { registerUploadTarget } from '../sftp/registry';
  import {
    breadcrumbs,
    formatBytes,
    formatDate,
    formatEta,
    formatMode,
    formatRate,
    joinPath,
    parentOf,
  } from '../util/format';

  let { tab }: { tab: Tab } = $props();

  interface Transfer extends TransferInfo {
    state: 'queued' | 'running' | 'done' | 'error' | 'cancelled';
    bytes_done: number;
    bytes_total: number;
    rate: number;
    message?: string;
    skipped?: number;
  }

  let sftpId = $state<string | null>(null);
  let cwd = $state('');
  let entries = $state<Entry[]>([]);
  let loading = $state(false);
  let error = $state('');
  let showHidden = $state(false);
  let sort = $state<{ key: 'name' | 'size' | 'modified' | 'mode'; dir: 1 | -1 }>({ key: 'name', dir: 1 });
  let selected = $state<Set<string>>(new Set());
  let anchor = $state<string | null>(null);
  let transfers = $state<Transfer[]>([]);
  let conflicts = $state<{ id: number; conflict_id: number; name: string; path: string }[]>([]);
  let applyAll = $state(false);
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  let dialog = $state<
    | { kind: 'mkdir' }
    | { kind: 'rename'; entry: Entry }
    | { kind: 'delete'; entries: Entry[] }
    | { kind: 'chmod'; entry: Entry }
    | null
  >(null);
  let resizing = false;

  const crumbs = $derived(breadcrumbs(cwd));
  const visible = $derived(showHidden ? entries : entries.filter((e) => !e.name.startsWith('.')));
  const sorted = $derived.by(() => {
    const k = sort.key;
    const isDir = (e: Entry) => e.kind === 'dir' || e.link_to_dir;
    return [...visible].sort((a, b) => {
      if (isDir(a) !== isDir(b)) return isDir(a) ? -1 : 1;
      let c: number;
      if (k === 'name') c = a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' });
      else if (k === 'size') c = a.size - b.size;
      else if (k === 'modified') c = (a.modified ?? 0) - (b.modified ?? 0);
      else c = (a.mode ?? 0) - (b.mode ?? 0);
      return c * sort.dir || a.name.localeCompare(b.name);
    });
  });
  const selectedEntries = $derived(sorted.filter((e) => selected.has(e.path)));
  const activeTransfers = $derived(transfers.filter((t) => t.state === 'queued' || t.state === 'running').length);

  // Events can arrive before `sftpUpload`/`sftpDownload` resolves; keep them until the transfer is registered.
  // Plain (non-reactive) buffer on purpose.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  const early = new Map<number, TransferEvent[]>();
  function register(infos: TransferInfo[]) {
    transfers.push(...infos.map((i) => ({ ...i, state: 'queued' as const, bytes_done: 0, bytes_total: 0, rate: 0 })));
    for (const i of infos) {
      for (const e of early.get(i.id) ?? []) apply(e);
      early.delete(i.id);
    }
  }

  const apply = (e: TransferEvent) => {
    const t = transfers.find((x) => x.id === ('id' in e ? e.id : -1));
    if (!t && 'id' in e) {
      early.set(e.id, [...(early.get(e.id) ?? []), e]);
      return;
    }
    switch (e.type) {
      case 'started':
        if (t) t.state = 'running';
        break;
      case 'progress':
        if (t) {
          t.bytes_done = e.bytes_done;
          t.bytes_total = e.bytes_total;
          t.rate = e.rate;
        }
        break;
      case 'conflict':
        conflicts.push({ id: e.id, conflict_id: e.conflict_id, name: e.name, path: e.path });
        break;
      case 'done':
        if (t) {
          t.state = 'done';
          t.skipped = e.skipped;
          t.bytes_done = t.bytes_total;
        }
        if (t?.direction === 'upload') refresh();
        break;
      case 'error':
        if (t) {
          t.state = 'error';
          t.message = e.message;
        }
        break;
      case 'cancelled':
        if (t) t.state = 'cancelled';
        if (t?.direction === 'upload') refresh();
        break;
    }
  };

  function fail(e: unknown) {
    error = (e as { message?: string })?.message ?? String(e);
  }

  async function load(path: string) {
    if (!sftpId) return;
    loading = true;
    error = '';
    try {
      const l = await api.sftpList(sftpId, path);
      cwd = l.path;
      entries = l.entries;
      selected = new Set();
      anchor = null;
    } catch (e) {
      fail(e);
    } finally {
      loading = false;
    }
  }
  const refresh = () => load(cwd || '.');

  // Open when the panel is shown for a live session; reset when the session changes or ends.
  $effect(() => {
    const sid = tab.sessionId;
    const want = tab.sftpOpen;
    untrack(() => {
      if (sftpId && (!want || !sid)) closeSftp();
      if (want && sid && !sftpId) openSftp(sid);
    });
  });

  async function openSftp(sessionId: string) {
    try {
      const id = await api.sftpOpen(sessionId, apply);
      if (tab.sessionId !== sessionId) {
        api.sftpClose(id).catch(() => {});
        return;
      }
      sftpId = id;
      await load(cwd || '.');
    } catch (e) {
      fail(e);
    }
  }
  function closeSftp() {
    const id = sftpId;
    sftpId = null;
    entries = [];
    if (id) api.sftpClose(id).catch(() => {});
  }
  onDestroy(closeSftp);

  // ---- uploads (also called by the window-level drag-drop handler) ----
  async function upload(paths: string[]) {
    if (!sftpId || !paths.length) return;
    try {
      const infos = await api.sftpUpload(sftpId, paths, cwd);
      register(infos);
    } catch (e) {
      fail(e);
    }
  }
  $effect(() => {
    const unregister = registerUploadTarget(tab.id, {
      upload,
      cwd: () => cwd,
      ready: () => !!sftpId,
    });
    return unregister;
  });

  async function pickFiles() {
    const r = await open({ multiple: true, directory: false, title: 'Upload files' });
    if (r) upload(Array.isArray(r) ? r : [r]);
  }
  async function pickFolder() {
    const r = await open({ multiple: true, directory: true, title: 'Upload folder' });
    if (r) upload(Array.isArray(r) ? r : [r]);
  }
  async function download(list: Entry[]) {
    if (!sftpId || !list.length) return;
    const dir = await open({ directory: true, multiple: false, title: 'Download to…' });
    if (!dir || Array.isArray(dir)) return;
    try {
      const infos = await api.sftpDownload(
        sftpId,
        list.map((e) => e.path),
        dir,
      );
      register(infos);
    } catch (e) {
      fail(e);
    }
  }

  async function answerConflict(res: api.Resolution) {
    const c = conflicts.shift();
    if (c && sftpId) await api.transferResolve(sftpId, c.conflict_id, res, applyAll);
    if (applyAll) {
      // Same transfer's later conflicts resolve automatically on the backend.
      applyAll = false;
    }
  }

  // ---- selection + navigation ----
  const isDirLike = (e: Entry) => e.kind === 'dir' || e.link_to_dir;

  function click(e: MouseEvent, ent: Entry) {
    if (e.shiftKey && anchor) {
      const a = sorted.findIndex((x) => x.path === anchor);
      const b = sorted.findIndex((x) => x.path === ent.path);
      const [lo, hi] = a < b ? [a, b] : [b, a];
      selected = new Set(sorted.slice(lo, hi + 1).map((x) => x.path));
    } else if (e.ctrlKey || e.metaKey) {
      // eslint-disable-next-line svelte/prefer-svelte-reactivity
      const s = new Set(selected);
      if (s.has(ent.path)) s.delete(ent.path);
      else s.add(ent.path);
      selected = s;
      anchor = ent.path;
    } else {
      selected = new Set([ent.path]);
      anchor = ent.path;
    }
  }
  function activate(ent: Entry) {
    if (isDirLike(ent)) load(ent.path);
    else download([ent]);
  }
  function rowKey(e: KeyboardEvent, ent: Entry) {
    if (e.key === 'Enter') activate(ent);
    else if (e.key === 'Delete') dialog = { kind: 'delete', entries: selectedEntries.length ? selectedEntries : [ent] };
    else if (e.key === 'F2') dialog = { kind: 'rename', entry: ent };
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const i = sorted.findIndex((x) => x.path === ent.path) + (e.key === 'ArrowDown' ? 1 : -1);
      const n = sorted[i];
      if (n) {
        selected = new Set([n.path]);
        anchor = n.path;
        (e.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLElement>('[role=row]')[i]?.focus();
      }
    }
  }

  function contextMenu(e: MouseEvent, ent: Entry | null) {
    e.preventDefault();
    if (ent && !selected.has(ent.path)) {
      selected = new Set([ent.path]);
      anchor = ent.path;
    }
    const sel = ent ? (selectedEntries.length ? selectedEntries : [ent]) : [];
    const one = sel.length === 1 ? sel[0] : null;
    const items: MenuItem[] = [];
    if (ent) {
      if (one && isDirLike(one)) items.push({ label: 'Open', action: () => load(one.path) });
      items.push({
        label: sel.length > 1 ? `Download ${sel.length} items…` : 'Download…',
        action: () => download(sel),
      });
      items.push({ label: 'Rename', disabled: !one, action: () => one && (dialog = { kind: 'rename', entry: one }) });
      items.push({
        label: 'Permissions…',
        disabled: !one,
        action: () => one && (dialog = { kind: 'chmod', entry: one }),
      });
      items.push({
        label: sel.length > 1 ? `Delete ${sel.length} items…` : 'Delete…',
        danger: true,
        action: () => (dialog = { kind: 'delete', entries: sel }),
      });
      items.push({ separator: true, label: '', action: () => {} });
    }
    items.push({ label: 'Upload files…', action: pickFiles });
    items.push({ label: 'Upload folder…', action: pickFolder });
    items.push({ label: 'New folder…', action: () => (dialog = { kind: 'mkdir' }) });
    items.push({ label: 'Refresh', action: refresh });
    menu = { x: e.clientX, y: e.clientY, items };
  }

  function setSort(key: typeof sort.key) {
    sort = sort.key === key ? { key, dir: sort.dir === 1 ? -1 : 1 } : { key, dir: 1 };
  }

  async function run(fn: () => Promise<unknown>) {
    try {
      await fn();
      await refresh();
    } catch (e) {
      fail(e);
    }
  }

  // ---- panel resizing ----
  function startResize(e: PointerEvent) {
    resizing = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function onResize(e: PointerEvent) {
    if (!resizing) return;
    const host = (e.currentTarget as HTMLElement).parentElement!.parentElement!.getBoundingClientRect();
    settings.setSftpHeight(Math.min(Math.max(host.bottom - e.clientY, 180), host.height - 120), false);
  }
  function endResize() {
    if (resizing) settings.setSftpHeight(settings.sftpHeight, true);
    resizing = false;
  }

  const kindIcon = (e: Entry) => (e.kind === 'dir' ? Folder : e.kind === 'symlink' ? Link : FileIcon);
</script>

<section class="panel" style:height="{settings.sftpHeight}px" aria-label="SFTP file browser">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="grip"
    role="separator"
    aria-orientation="horizontal"
    aria-valuenow={settings.sftpHeight}
    aria-label="Resize file browser"
    tabindex="0"
    onpointerdown={startResize}
    onpointermove={onResize}
    onpointerup={endResize}
    onkeydown={(e) => {
      if (e.key === 'ArrowUp') settings.setSftpHeight(settings.sftpHeight + 24, true);
      if (e.key === 'ArrowDown') settings.setSftpHeight(settings.sftpHeight - 24, true);
    }}
  ></div>

  <header class="toolbar">
    <button
      class="icon-btn"
      title="Parent folder"
      aria-label="Parent folder"
      disabled={!sftpId || cwd === '/'}
      onclick={() => load(parentOf(cwd))}
    >
      <ArrowUp size={15} />
    </button>
    <nav class="crumbs" aria-label="Path">
      {#each crumbs as c, i (c.path)}
        {#if i > 1}<span class="sep">/</span>{/if}
        <button class="crumb" onclick={() => load(c.path)} aria-current={i === crumbs.length - 1 ? 'page' : undefined}>
          {c.name}
        </button>
      {/each}
    </nav>
    <span class="grow"></span>
    <button class="icon-btn" title="Refresh" aria-label="Refresh" onclick={refresh} disabled={!sftpId}>
      <RefreshCw size={15} class={loading ? 'spin' : ''} />
    </button>
    <button
      class="icon-btn"
      title={showHidden ? 'Hide dotfiles' : 'Show dotfiles'}
      aria-label="Toggle hidden files"
      aria-pressed={showHidden}
      onclick={() => (showHidden = !showHidden)}
    >
      {#if showHidden}<Eye size={15} />{:else}<EyeOff size={15} />{/if}
    </button>
    <button
      class="icon-btn"
      title="New folder"
      aria-label="New folder"
      onclick={() => (dialog = { kind: 'mkdir' })}
      disabled={!sftpId}
    >
      <FolderPlus size={15} />
    </button>
    <button class="btn" onclick={pickFiles} disabled={!sftpId}><Upload size={14} /> Upload</button>
    <button class="btn" onclick={pickFolder} disabled={!sftpId}><FolderUp size={14} /> Folder</button>
    <button class="btn" onclick={() => download(selectedEntries)} disabled={!selectedEntries.length}>
      <Download size={14} /> Download
    </button>
    <button
      class="icon-btn"
      title="Close file browser (Ctrl+Shift+F)"
      aria-label="Close file browser"
      onclick={() => tabsStore.toggleSftp(tab.id)}
    >
      <X size={15} />
    </button>
  </header>

  <div class="body">
    <div
      class="files"
      role="grid"
      tabindex="-1"
      aria-label="Remote files"
      aria-rowcount={sorted.length}
      oncontextmenu={(e) => contextMenu(e, null)}
    >
      <div class="row head" role="row">
        {#each [['name', 'Name'], ['size', 'Size'], ['modified', 'Modified'], ['mode', 'Permissions']] as [k, label]}
          <button
            class="cell hbtn {k}"
            role="columnheader"
            aria-sort={sort.key === k ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'}
            onclick={() => setSort(k as typeof sort.key)}
          >
            {label}
            {#if sort.key === k}{#if sort.dir === 1}<ChevronUp size={12} />{:else}<ChevronDown size={12} />{/if}{/if}
          </button>
        {/each}
      </div>
      <div class="list">
        {#if error}<p class="msg err" role="alert">{error}</p>{/if}
        {#if !sftpId && !error}<p class="msg">{tab.sessionId ? 'Opening SFTP…' : 'Connect to browse files.'}</p>{/if}
        {#each sorted as ent (ent.path)}
          {@const Icon = kindIcon(ent)}
          <div
            class="row item"
            class:sel={selected.has(ent.path)}
            role="row"
            tabindex="0"
            aria-selected={selected.has(ent.path)}
            onclick={(e) => click(e, ent)}
            ondblclick={() => activate(ent)}
            onkeydown={(e) => rowKey(e, ent)}
            oncontextmenu={(e) => {
              e.stopPropagation();
              contextMenu(e, ent);
            }}
          >
            <span class="cell name" role="gridcell">
              <Icon size={15} class={isDirLike(ent) ? 'dir' : ''} /> <span class="truncate">{ent.name}</span>
            </span>
            <span class="cell size" role="gridcell">{ent.kind === 'dir' ? '' : formatBytes(ent.size)}</span>
            <span class="cell modified" role="gridcell">{formatDate(ent.modified)}</span>
            <span class="cell mode" role="gridcell">{formatMode(ent.mode, ent.kind)}</span>
          </div>
        {/each}
        {#if sftpId && !loading && !sorted.length && !error}<p class="msg">This folder is empty.</p>{/if}
      </div>
    </div>

    {#if transfers.length}
      <aside class="queue" aria-label="Transfers">
        <div class="qhead">
          <b>Transfers</b>
          {#if activeTransfers}<span class="muted">({activeTransfers} active)</span>{/if}
          <span class="grow"></span>
          <button
            class="btn btn-ghost"
            onclick={() => (transfers = transfers.filter((t) => t.state === 'queued' || t.state === 'running'))}
          >
            Clear finished
          </button>
        </div>
        <div class="qlist">
          {#each [...transfers].reverse() as t (t.id)}
            <div class="titem" class:failed={t.state === 'error'}>
              <div class="trow">
                {#if t.direction === 'upload'}<Upload size={13} />{:else}<Download size={13} />{/if}
                <span class="truncate tname" title={t.name}>{t.name}{t.is_dir ? '/' : ''}</span>
                {#if t.state === 'queued' || t.state === 'running'}
                  <button
                    class="icon-btn"
                    aria-label="Cancel {t.name}"
                    title="Cancel"
                    onclick={() => sftpId && api.transferCancel(sftpId, t.id)}
                  >
                    <X size={13} />
                  </button>
                {/if}
              </div>
              <div
                class="bar"
                role="progressbar"
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow={t.bytes_total ? Math.round((t.bytes_done / t.bytes_total) * 100) : 0}
              >
                <div
                  class="fill {t.state}"
                  style:width="{t.state === 'done' ? 100 : t.bytes_total ? (t.bytes_done / t.bytes_total) * 100 : 0}%"
                ></div>
              </div>
              <div class="tmeta muted">
                {#if t.state === 'running'}
                  {formatBytes(t.bytes_done)} / {formatBytes(t.bytes_total)} · {formatRate(
                    t.rate,
                  )}{#if formatEta(t.bytes_total - t.bytes_done, t.rate)}
                    · {formatEta(t.bytes_total - t.bytes_done, t.rate)} left{/if}
                {:else if t.state === 'queued'}Waiting…
                {:else if t.state === 'done'}Done{t.skipped ? ` (${t.skipped} skipped)` : ''} · {formatBytes(
                    t.bytes_total,
                  )}
                {:else if t.state === 'cancelled'}Cancelled
                {:else}<span class="text-danger" title={t.message}>Failed: {t.message}</span>{/if}
              </div>
            </div>
          {/each}
        </div>
      </aside>
    {/if}
  </div>
</section>

{#if menu}<ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />{/if}

{#if dialog?.kind === 'mkdir'}
  <PromptDialog
    title="New folder"
    label="Folder name"
    submitLabel="Create"
    oncancel={() => (dialog = null)}
    onsubmit={(n) => {
      dialog = null;
      run(() => api.sftpMkdir(sftpId!, joinPath(cwd, n)));
    }}
  />
{:else if dialog?.kind === 'rename'}
  {@const ent = dialog.entry}
  <PromptDialog
    title="Rename"
    label="New name"
    initial={ent.name}
    submitLabel="Rename"
    oncancel={() => (dialog = null)}
    onsubmit={(n) => {
      const { name, path } = ent;
      dialog = null;
      if (n !== name) run(() => api.sftpRename(sftpId!, path, joinPath(parentOf(path), n)));
    }}
  />
{:else if dialog?.kind === 'delete'}
  {@const list = dialog.entries}
  <ConfirmDialog
    title="Delete {list.length > 1 ? list.length + ' items' : '“' + list[0].name + '”'}?"
    message={list.some((e) => e.kind === 'dir')
      ? 'Folders are deleted together with everything inside them. This cannot be undone.'
      : 'This cannot be undone.'}
    confirmLabel="Delete"
    oncancel={() => (dialog = null)}
    onconfirm={() => {
      const items = [...list];
      dialog = null;
      run(async () => {
        for (const e of items) await api.sftpDelete(sftpId!, e.path, e.kind === 'dir');
      });
    }}
  />
{:else if dialog?.kind === 'chmod'}
  {@const ent = dialog.entry}
  <ChmodDialog
    name={ent.path}
    mode={ent.mode}
    oncancel={() => (dialog = null)}
    onsubmit={(m) => {
      const { path } = ent;
      dialog = null;
      run(() => api.sftpChmod(sftpId!, path, m));
    }}
  />
{/if}

{#if conflicts.length}
  {@const c = conflicts[0]}
  <Modal title="File already exists" width={460}>
    <p class="m-0"><b>{c.name}</b> already exists in the destination.</p>
    <p class="m-0 break-all text-[12px] text-muted">{c.path}</p>
    <label class="flex items-center gap-2">
      <input type="checkbox" bind:checked={applyAll} /> Apply to the rest of this transfer
    </label>
    <div class="flex flex-wrap justify-end gap-2">
      <button class="btn" onclick={() => answerConflict('skip')}>Skip</button>
      <button class="btn" onclick={() => answerConflict('rename')}>Keep both</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn btn-danger" autofocus onclick={() => answerConflict('overwrite')}>Overwrite</button>
    </div>
  </Modal>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--line);
    background: var(--surface);
    position: relative;
    min-height: 0;
    flex: none;
  }
  .grip {
    position: absolute;
    top: -3px;
    left: 0;
    right: 0;
    height: 6px;
    cursor: ns-resize;
    z-index: 5;
  }
  .grip:hover,
  .grip:focus-visible {
    background: var(--accent);
    opacity: 0.5;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--line);
  }
  .grow {
    flex: 1;
  }
  .crumbs {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    overflow-x: auto;
    white-space: nowrap;
  }
  .crumb {
    background: none;
    border: 0;
    color: var(--fg);
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .crumb:hover {
    background: var(--surface-2);
  }
  .crumb[aria-current='page'] {
    font-weight: 600;
  }
  .sep {
    color: var(--muted);
  }
  .body {
    display: flex;
    min-height: 0;
    flex: 1;
  }
  .files {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .list {
    overflow-y: auto;
    flex: 1;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(160px, 1fr) 90px 140px 100px;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
  }
  .head {
    border-bottom: 1px solid var(--line);
    color: var(--muted);
    font-size: 12px;
  }
  .hbtn {
    background: none;
    border: 0;
    color: inherit;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 5px 0;
    cursor: pointer;
    text-align: left;
  }
  .hbtn:hover {
    color: var(--fg);
  }
  .hbtn.size,
  .cell.size {
    justify-content: flex-end;
    text-align: right;
  }
  .item {
    height: 28px;
    cursor: default;
    user-select: none;
  }
  .item:hover {
    background: var(--surface-2);
  }
  .item.sel {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .item:focus-visible {
    outline-offset: -2px;
  }
  .cell {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .cell.size,
  .cell.modified,
  .cell.mode {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .cell.mode {
    font-family: ui-monospace, monospace;
    font-size: 12px;
  }
  :global(.dir) {
    color: var(--accent);
  }
  .msg {
    text-align: center;
    color: var(--muted);
    padding: 20px;
    margin: 0;
  }
  .msg.err {
    color: var(--danger);
  }
  .queue {
    width: 320px;
    flex: none;
    border-left: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .qhead {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
  }
  .qlist {
    overflow-y: auto;
    padding: 6px 10px;
    display: grid;
    gap: 10px;
    align-content: start;
  }
  .trow {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .tname {
    flex: 1;
    min-width: 0;
  }
  .bar {
    height: 5px;
    background: var(--surface-2);
    border-radius: 99px;
    overflow: hidden;
    margin: 4px 0;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 120ms linear;
  }
  .fill.done {
    background: var(--ok);
  }
  .fill.error {
    background: var(--danger);
  }
  .fill.cancelled {
    background: var(--muted);
  }
  .tmeta {
    font-size: 11.5px;
  }
  .muted {
    color: var(--muted);
  }
  :global(.spin) {
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>

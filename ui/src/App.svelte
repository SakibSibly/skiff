<script lang="ts">
  import { onMount } from 'svelte';
  import HostsPage from './lib/components/HostsPage.svelte';
  import OsSprite from './lib/components/OsSprite.svelte';
  import TabBar from './lib/components/TabBar.svelte';
  import Terminal from './lib/components/Terminal.svelte';
  import SftpPanel from './lib/components/SftpPanel.svelte';
  import { getCurrentWebview } from '@tauri-apps/api/webview';
  import { getUploadTarget } from './lib/sftp/registry';
  import { zoomStep } from './lib/util/zoom';
  import { altDigit, tabIndexForDigit } from './lib/util/tabkey';
  import HostDialog from './lib/components/HostDialog.svelte';
  import ConfirmDialog from './lib/components/ConfirmDialog.svelte';
  import PromptDialog from './lib/components/PromptDialog.svelte';
  import ImportDialog from './lib/components/ImportDialog.svelte';
  import SettingsDialog from './lib/components/SettingsDialog.svelte';
  import CommandPalette, { type PaletteAction } from './lib/components/CommandPalette.svelte';
  import { hostsStore } from './lib/stores/hosts.svelte';
  import { tabsStore, paramsForHost } from './lib/stores/tabs.svelte';
  import { settings } from './lib/stores/settings.svelte';
  import {
    deleteHost,
    duplicateHost,
    createGroup,
    renameGroup,
    deleteGroup,
    type Host,
    type Group,
  } from './lib/api/hosts';

  let searchEl = $state<HTMLInputElement>();
  let hostDialog = $state<{ host: Host | null; group?: string | null } | null>(null);
  let confirm = $state<{ title: string; message: string; label: string; run: () => Promise<void> } | null>(null);
  let groupDialog = $state<{ title: string; initial: string; run: (name: string) => Promise<void> } | null>(null);
  let importOpen = $state(false);
  let paletteOpen = $state(false);
  let hud = $state('');
  let hudTimer: ReturnType<typeof setTimeout> | undefined;

  function flash(msg: string) {
    hud = msg;
    clearTimeout(hudTimer);
    hudTimer = setTimeout(() => (hud = ''), 1400);
  }
  function zoomTerm(step: 1 | -1 | 0) {
    const size = settings.zoomTerminal(step === 0 ? 'reset' : step);
    flash(`Terminal font size ${size}px`);
  }
  function zoomUi(delta: number) {
    settings.setUiScale(settings.uiScale + delta);
    flash(`Interface size ${Math.round(settings.uiScale * 100)}%`);
  }
  let notice = $state('');
  let dropping = $state(false);
  const dropTarget = $derived(
    tabsStore.active && tabsStore.active.sessionId ? getUploadTarget(tabsStore.active.id) : undefined,
  );

  function fail(e: unknown) {
    notice = (e as { message?: string })?.message ?? String(e);
    setTimeout(() => (notice = ''), 6000);
  }

  onMount(() => {
    settings.load();
    hostsStore.load();
    const onHud = (e: Event) => flash((e as CustomEvent<string>).detail);
    window.addEventListener('skiff-hud', onHud);
    let unlisten: (() => void) | undefined;
    // OS file drag-and-drop gives real paths (not available to plain HTML5 drop events).
    getCurrentWebview()
      .onDragDropEvent(async (ev) => {
        const p = ev.payload;
        if (p.type === 'enter' || p.type === 'over') dropping = true;
        else if (p.type === 'leave') dropping = false;
        else if (p.type === 'drop') {
          dropping = false;
          const tab = tabsStore.active;
          if (!tab?.sessionId || !p.paths.length) return fail({ message: 'Connect to a host first to upload files.' });
          if (!tab.sftpOpen) tab.sftpOpen = true;
          for (let i = 0; i < 50; i++) {
            const t = getUploadTarget(tab.id);
            if (t?.ready()) return void (await t.upload(p.paths));
            await new Promise((r) => setTimeout(r, 100));
          }
          fail({ message: 'The file browser did not open in time; try again.' });
        }
      })
      .then((u) => (unlisten = u))
      .catch(() => {});
    return () => {
      unlisten?.();
      window.removeEventListener('skiff-hud', onHud);
    };
  });

  $effect(() => {
    document.documentElement.dataset.theme = settings.resolved;
  });

  // Whole-interface zoom (text, icons and spacing scale together).
  $effect(() => {
    const scale = settings.uiScale;
    getCurrentWebview()
      .setZoom(scale)
      .catch(() => {});
  });

  function connectHost(h: Host) {
    tabsStore.open(h.label, paramsForHost(h));
  }
  function connectQuick(t: { username: string; host: string; port: number }) {
    tabsStore.open(`${t.username}@${t.host}`, {
      host: t.host,
      port: t.port,
      username: t.username,
      auth: { kind: 'password' },
      save_secret: false,
    });
    hostsStore.query = '';
  }

  function askDeleteHost(h: Host) {
    confirm = {
      title: 'Delete host?',
      message: `“${h.label}” and any password or passphrase saved for it in the system keyring will be permanently deleted.`,
      label: 'Delete',
      run: async () => {
        await deleteHost(h.id);
        await hostsStore.load();
      },
    };
  }
  function askDeleteGroup(g: Group) {
    confirm = {
      title: 'Delete group?',
      message: `The group “${g.name}” will be removed. Its hosts are kept and become ungrouped.`,
      label: 'Delete group',
      run: async () => {
        await deleteGroup(g.id);
        await hostsStore.load();
      },
    };
  }
  async function runConfirm() {
    const c = confirm;
    confirm = null;
    try {
      await c?.run();
    } catch (e) {
      fail(e);
    }
  }

  async function dup(h: Host) {
    try {
      await duplicateHost(h.id);
      await hostsStore.load();
    } catch (e) {
      fail(e);
    }
  }

  const actions = $derived<PaletteAction[]>([
    { id: 'new-host', label: 'New host…', hint: 'Ctrl+Shift+T', run: () => (hostDialog = { host: null }) },
    { id: 'settings', label: 'Open settings', hint: 'Ctrl+,', run: () => (settings.settingsOpen = true) },
    {
      id: 'theme',
      label: 'Toggle theme (system → light → dark)',
      hint: `now: ${settings.theme}`,
      run: () => settings.cycleTheme(),
    },
    { id: 'zoom-in', label: 'Terminal: increase font size', hint: 'Ctrl+=', run: () => zoomTerm(1) },
    { id: 'zoom-out', label: 'Terminal: decrease font size', hint: 'Ctrl+-', run: () => zoomTerm(-1) },
    { id: 'zoom-reset', label: 'Terminal: reset font size', hint: 'Ctrl+0', run: () => zoomTerm(0) },
    {
      id: 'ui-bigger',
      label: 'Interface: larger',
      hint: `${Math.round(settings.uiScale * 100)}%`,
      run: () => zoomUi(0.1),
    },
    {
      id: 'ui-smaller',
      label: 'Interface: smaller',
      hint: `${Math.round(settings.uiScale * 100)}%`,
      run: () => zoomUi(-0.1),
    },
    {
      id: 'ui-reset',
      label: 'Interface: reset size',
      run: () => {
        settings.setUiScale(1);
        flash('Interface size 100%');
      },
    },
    { id: 'hosts', label: 'Go to Hosts', hint: 'Alt+0', run: () => tabsStore.showHome() },
    { id: 'import', label: 'Import hosts from ~/.ssh/config', run: () => (importOpen = true) },
    ...(tabsStore.active
      ? [
          {
            id: 'sftp',
            label: 'Toggle file browser (SFTP) for this tab',
            hint: 'Ctrl+Shift+F',
            run: () => tabsStore.toggleSftp(),
          },
          {
            id: 'close-tab',
            label: 'Close tab',
            hint: 'Ctrl+Shift+W',
            run: () => tabsStore.close(tabsStore.active!.id),
          },
        ]
      : []),
    ...tabsStore.tabs.map((t) => ({
      id: `tab-${t.id}`,
      label: `Switch to tab: ${t.title}`,
      hint: tabsStore.tabs.indexOf(t) < 8 ? `${t.status} · Alt+${tabsStore.tabs.indexOf(t) + 1}` : t.status,
      run: () => (tabsStore.activeId = t.id),
    })),
    ...hostsStore.hosts.map((h) => ({
      id: `host-${h.id}`,
      label: `Connect: ${h.label}`,
      hint: `${h.username}@${h.hostname}`,
      run: () => connectHost(h),
    })),
  ]);

  function onkeydown(e: KeyboardEvent) {
    const z = zoomStep(e);
    if (z !== null && !settings.settingsOpen && !paletteOpen) {
      e.preventDefault();
      zoomTerm(z);
      return;
    }
    if (e.key === ',' && (e.ctrlKey || e.metaKey) && !e.altKey) {
      e.preventDefault();
      settings.settingsOpen = true;
      return;
    }
    const digit = altDigit(e);
    if (digit === 0) {
      e.preventDefault();
      tabsStore.showHome();
      return;
    }
    if (digit !== null) {
      e.preventDefault();
      const i = tabIndexForDigit(digit, tabsStore.tabs.length);
      if (i !== null) tabsStore.activeId = tabsStore.tabs[i].id;
      return;
    }
    const mod = e.ctrlKey || e.metaKey;
    if (!mod || e.altKey) return;
    const k = e.key.toLowerCase();
    const inTerm = (e.target as HTMLElement)?.closest?.('.xterm') != null;
    // Plain Ctrl+<key> shortcuts are only taken outside the terminal (they are shell keys there);
    // Ctrl+Shift+<key> variants work everywhere.
    const plain = !e.shiftKey && !inTerm;
    if (k === 'tab') {
      e.preventDefault();
      tabsStore.cycle(e.shiftKey ? -1 : 1);
    } else if (k === 'k' && (plain || e.shiftKey)) {
      e.preventDefault();
      tabsStore.showHome();
      setTimeout(() => searchEl?.focus(), 0);
    } else if (k === 't' && (plain || e.shiftKey)) {
      e.preventDefault();
      hostDialog = { host: null };
    } else if (k === 'w' && (plain || e.shiftKey)) {
      if (tabsStore.activeId) {
        e.preventDefault();
        tabsStore.close(tabsStore.activeId);
      }
    } else if (k === 'p' && e.shiftKey) {
      e.preventDefault();
      paletteOpen = !paletteOpen;
    } else if (k === 'f' && e.shiftKey) {
      if (tabsStore.activeId) {
        e.preventDefault();
        tabsStore.toggleSftp();
      }
    }
  }
</script>

<svelte:window {onkeydown} />

<OsSprite />

<div class="flex h-full">
  <main class="flex min-w-0 flex-1 flex-col">
    <TabBar />
    <div class="relative min-h-0 flex-1 bg-bg">
      {#each tabsStore.tabs as t (t.id)}
        <div class="absolute inset-0 flex flex-col" class:hidden={t.id !== tabsStore.activeId}>
          <Terminal
            tab={t}
            active={t.id === tabsStore.activeId}
            onedit={(id) => {
              const h = hostsStore.byId(id);
              if (h) hostDialog = { host: h };
            }}
          />
          {#if t.sftpOpen}<SftpPanel tab={t} />{/if}
        </div>
      {/each}
      <div class="absolute inset-0" class:hidden={!tabsStore.homeActive}>
        <HostsPage
          bind:searchEl
          onconnect={connectHost}
          onquick={connectQuick}
          onadd={(group) => (hostDialog = { host: null, group })}
          onedit={(h) => (hostDialog = { host: h })}
          onduplicate={dup}
          ondelete={askDeleteHost}
          onerror={fail}
          onaddgroup={(parent) =>
            (groupDialog = {
              title: parent ? `New subgroup in ${parent.name}` : 'New group',
              initial: '',
              run: async (n) => {
                await createGroup(n, parent?.id);
                await hostsStore.load();
              },
            })}
          onrenamegroup={(g) =>
            (groupDialog = {
              title: 'Rename group',
              initial: g.name,
              run: async (n) => {
                await renameGroup(g.id, n);
                await hostsStore.load();
              },
            })}
          ondeletegroup={askDeleteGroup}
          onimport={() => (importOpen = true)}
        />
      </div>
    </div>
    <footer class="flex h-6 items-center gap-3 border-t border-line bg-surface px-3 text-[13px] text-muted">
      {#if tabsStore.active}
        <span>{tabsStore.active.params.username}@{tabsStore.active.params.host}:{tabsStore.active.params.port}</span>
        <span>{tabsStore.active.status}</span>
      {:else}
        <span>{hostsStore.hosts.length} host{hostsStore.hosts.length === 1 ? '' : 's'}</span>
      {/if}
      {#if hostsStore.error}<span class="text-danger">Database error: {hostsStore.error}</span>{/if}
    </footer>
  </main>
</div>

{#if hostDialog}
  <HostDialog
    host={hostDialog.host}
    groups={hostsStore.groups}
    defaults={hostDialog.group ? { group_id: hostDialog.group } : {}}
    onsaved={async () => {
      hostDialog = null;
      await hostsStore.load();
    }}
    oncancel={() => (hostDialog = null)}
  />
{/if}
{#if confirm}
  <ConfirmDialog
    title={confirm.title}
    message={confirm.message}
    confirmLabel={confirm.label}
    onconfirm={runConfirm}
    oncancel={() => (confirm = null)}
  />
{/if}
{#if groupDialog}
  {@const gd = groupDialog}
  <PromptDialog
    title={gd.title}
    label="Name"
    initial={gd.initial}
    onsubmit={async (n) => {
      // Read before closing: `gd` is derived from `groupDialog`, which becomes null below.
      const run = gd.run;
      groupDialog = null;
      try {
        await run(n);
      } catch (e) {
        fail(e);
      }
    }}
    oncancel={() => (groupDialog = null)}
  />
{/if}
{#if settings.settingsOpen}
  <SettingsDialog onclose={() => (settings.settingsOpen = false)} />
{/if}
{#if paletteOpen}
  <CommandPalette {actions} onclose={() => (paletteOpen = false)} />
{/if}
{#if importOpen}
  <ImportDialog onclose={() => (importOpen = false)} ondone={() => hostsStore.load()} />
{/if}
{#if dropping}
  <div
    class="pointer-events-none fixed inset-3 z-[65] grid place-items-center rounded-xl border-2 border-dashed border-accent bg-surface/80 text-lg font-medium backdrop-blur-sm"
    role="status"
  >
    {#if tabsStore.active?.sessionId}Drop files or folders to upload to {dropTarget?.cwd() ||
        'the remote home folder'}{:else}Connect to a host to upload files{/if}
  </div>
{/if}
{#if hud}
  <div
    class="pointer-events-none fixed bottom-10 right-5 z-[80] rounded-full border border-line bg-surface px-4 py-1.5 text-[14px] shadow-md"
    role="status"
    aria-live="polite"
  >
    {hud}
  </div>
{/if}
{#if notice}
  <div
    class="fixed bottom-8 left-1/2 z-[60] -translate-x-1/2 rounded-md border border-danger bg-surface px-4 py-2 shadow-md"
    role="alert"
  >
    {notice}
  </div>
{/if}

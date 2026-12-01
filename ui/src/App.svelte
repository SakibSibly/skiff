<script lang="ts">
  import { onMount } from 'svelte';
  import Sidebar from './lib/components/Sidebar.svelte';
  import TabBar from './lib/components/TabBar.svelte';
  import Terminal from './lib/components/Terminal.svelte';
  import Welcome from './lib/components/Welcome.svelte';
  import HostDialog from './lib/components/HostDialog.svelte';
  import ConfirmDialog from './lib/components/ConfirmDialog.svelte';
  import PromptDialog from './lib/components/PromptDialog.svelte';
  import ImportDialog from './lib/components/ImportDialog.svelte';
  import { hostsStore } from './lib/stores/hosts.svelte';
  import { tabsStore, paramsForHost } from './lib/stores/tabs.svelte';
  import { settings } from './lib/stores/settings.svelte';
  import { deleteHost, duplicateHost, createGroup, renameGroup, deleteGroup, type Host, type Group } from './lib/api/hosts';

  let searchEl = $state<HTMLInputElement>();
  let hostDialog = $state<{ host: Host | null } | null>(null);
  let confirm = $state<{ title: string; message: string; label: string; run: () => Promise<void> } | null>(null);
  let groupDialog = $state<{ title: string; initial: string; run: (name: string) => Promise<void> } | null>(null);
  let importOpen = $state(false);
  let notice = $state('');

  function fail(e: unknown) {
    notice = (e as { message?: string })?.message ?? String(e);
    setTimeout(() => (notice = ''), 6000);
  }

  onMount(() => {
    settings.load();
    hostsStore.load();
  });

  $effect(() => {
    document.documentElement.dataset.theme = settings.resolved;
  });

  function connectHost(h: Host) {
    tabsStore.open(h.label, paramsForHost(h));
  }
  function connectQuick(t: { username: string; host: string; port: number }) {
    tabsStore.open(`${t.username}@${t.host}`, {
      host: t.host, port: t.port, username: t.username, auth: { kind: 'password' }, save_secret: false,
    });
    hostsStore.query = '';
  }

  function askDeleteHost(h: Host) {
    confirm = {
      title: 'Delete host?',
      message: `“${h.label}” and any password or passphrase saved for it in the system keyring will be permanently deleted.`,
      label: 'Delete',
      run: async () => { await deleteHost(h.id); await hostsStore.load(); },
    };
  }
  function askDeleteGroup(g: Group) {
    confirm = {
      title: 'Delete group?',
      message: `The group “${g.name}” will be removed. Its hosts are kept and become ungrouped.`,
      label: 'Delete group',
      run: async () => { await deleteGroup(g.id); await hostsStore.load(); },
    };
  }
  async function runConfirm() {
    const c = confirm;
    confirm = null;
    try { await c?.run(); } catch (e) { fail(e); }
  }

  async function dup(h: Host) {
    try { await duplicateHost(h.id); await hostsStore.load(); } catch (e) { fail(e); }
  }

  function onkeydown(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (!mod || e.altKey) return;
    const k = e.key.toLowerCase();
    const inTerm = (e.target as HTMLElement)?.closest?.('.xterm') != null;
    // Plain Ctrl+<key> shortcuts are only taken outside the terminal (they are shell keys there);
    // Ctrl+Shift+<key> variants work everywhere.
    const plain = !e.shiftKey && !inTerm;
    if (k === 'tab') { e.preventDefault(); tabsStore.cycle(e.shiftKey ? -1 : 1); }
    else if (k === 'k' && (plain || e.shiftKey)) { e.preventDefault(); if (!settings.sidebarOpen) settings.toggleSidebar(); setTimeout(() => searchEl?.focus(), 0); }
    else if (k === 't' && (plain || e.shiftKey)) { e.preventDefault(); hostDialog = { host: null }; }
    else if (k === 'w' && (plain || e.shiftKey)) { if (tabsStore.activeId) { e.preventDefault(); tabsStore.close(tabsStore.activeId); } }
    else if (k === 'b' && (plain || e.shiftKey)) { e.preventDefault(); settings.toggleSidebar(); }
  }
</script>

<svelte:window {onkeydown} />

<div class="flex h-full">
  {#if settings.sidebarOpen}
    <Sidebar
      bind:searchEl
      onconnect={connectHost}
      onquick={connectQuick}
      onadd={() => (hostDialog = { host: null })}
      onedit={(h) => (hostDialog = { host: h })}
      onduplicate={dup}
      ondelete={askDeleteHost}
      onaddgroup={(parent) => (groupDialog = { title: parent ? `New subgroup in ${parent.name}` : 'New group', initial: '', run: async (n) => { await createGroup(n, parent?.id); await hostsStore.load(); } })}
      onrenamegroup={(g) => (groupDialog = { title: 'Rename group', initial: g.name, run: async (n) => { await renameGroup(g.id, n); await hostsStore.load(); } })}
      ondeletegroup={askDeleteGroup}
      onimport={() => (importOpen = true)}
    />
  {/if}

  <main class="flex min-w-0 flex-1 flex-col">
    <TabBar />
    <div class="relative min-h-0 flex-1 bg-bg">
      {#each tabsStore.tabs as t (t.id)}
        <Terminal tab={t} active={t.id === tabsStore.activeId} />
      {/each}
      {#if !tabsStore.tabs.length}
        <Welcome hasHosts={hostsStore.hosts.length > 0} onadd={() => (hostDialog = { host: null })} onimport={() => (importOpen = true)} />
      {/if}
    </div>
    <footer class="flex h-6 items-center gap-3 border-t border-line bg-surface px-3 text-[12px] text-muted">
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
    onsaved={async () => { hostDialog = null; await hostsStore.load(); }}
    oncancel={() => (hostDialog = null)}
  />
{/if}
{#if confirm}
  <ConfirmDialog title={confirm.title} message={confirm.message} confirmLabel={confirm.label} onconfirm={runConfirm} oncancel={() => (confirm = null)} />
{/if}
{#if groupDialog}
  {@const gd = groupDialog}
  <PromptDialog title={gd.title} label="Name" initial={gd.initial} onsubmit={async (n) => { groupDialog = null; try { await gd.run(n); } catch (e) { fail(e); } }} oncancel={() => (groupDialog = null)} />
{/if}
{#if importOpen}
  <ImportDialog onclose={() => (importOpen = false)} ondone={() => hostsStore.load()} />
{/if}
{#if notice}
  <div class="fixed bottom-8 left-1/2 z-[60] -translate-x-1/2 rounded-md border border-danger bg-surface px-4 py-2 shadow-md" role="alert">{notice}</div>
{/if}

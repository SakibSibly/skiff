<script lang="ts">
  import { X, PanelLeft, Sun, Moon, MonitorCog } from '@lucide/svelte';
  import { tabsStore } from '../stores/tabs.svelte';
  import { settings } from '../stores/settings.svelte';

  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);
</script>

<div class="flex h-10 items-stretch border-b border-line bg-surface" role="tablist" aria-label="Sessions">
  <button class="icon-btn m-1.5" title="Toggle sidebar (Ctrl+B)" aria-label="Toggle sidebar" onclick={() => settings.toggleSidebar()}><PanelLeft size={16} /></button>
  <div class="flex min-w-0 flex-1 items-stretch gap-0.5 overflow-x-auto pt-1.5">
    {#each tabsStore.tabs as t, i (t.id)}
      <div
        class="tab"
        class:active={t.id === tabsStore.activeId}
        class:over={dragOver === i && dragFrom !== i}
        role="tab"
        tabindex="0"
        aria-selected={t.id === tabsStore.activeId}
        draggable="true"
        ondragstart={(e) => { dragFrom = i; e.dataTransfer?.setData('text/plain', t.id); }}
        ondragover={(e) => { e.preventDefault(); dragOver = i; }}
        ondragleave={() => (dragOver = null)}
        ondrop={(e) => { e.preventDefault(); if (dragFrom !== null) tabsStore.move(dragFrom, i); dragFrom = dragOver = null; }}
        ondragend={() => (dragFrom = dragOver = null)}
        onclick={() => (tabsStore.activeId = t.id)}
        onauxclick={(e) => e.button === 1 && tabsStore.close(t.id)}
        onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (tabsStore.activeId = t.id)}
      >
        <span class="status {t.status}" title={t.status}></span>
        <span class="truncate">{t.title}</span>
        <button class="icon-btn close" aria-label="Close {t.title}" onclick={(e) => { e.stopPropagation(); tabsStore.close(t.id); }}><X size={13} /></button>
      </div>
    {/each}
  </div>
  <button class="icon-btn m-1.5" title="Theme: {settings.theme} (click to change)" aria-label="Change theme, current {settings.theme}" onclick={() => settings.cycleTheme()}>
    {#if settings.theme === 'system'}<MonitorCog size={16} />{:else if settings.theme === 'light'}<Sun size={16} />{:else}<Moon size={16} />{/if}
  </button>
</div>

<style>
  .tab { display: flex; align-items: center; gap: 8px; min-width: 120px; max-width: 220px; padding: 0 6px 0 12px; border-radius: 8px 8px 0 0; color: var(--muted); cursor: pointer; border: 1px solid transparent; border-bottom: 0; transition: background var(--dur) ease-out, color var(--dur) ease-out; }
  .tab:hover { background: var(--surface-2); color: var(--fg); }
  .tab.active { background: var(--bg); color: var(--fg); border-color: var(--line); margin-bottom: -1px; }
  .tab.over { box-shadow: inset 2px 0 0 var(--accent); }
  .close { margin-left: auto; opacity: 0; }
  .tab:hover .close, .tab.active .close, .close:focus-visible { opacity: 1; }
  .status { width: 8px; height: 8px; border-radius: 50%; flex: none; background: var(--muted); }
  .status.connected { background: var(--ok); }
  .status.connecting, .status.authenticating { background: var(--warn); }
  .status.disconnected { background: var(--danger); }
</style>

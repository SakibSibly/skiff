<script lang="ts">
  import { X, LayoutGrid, Sun, Moon, MonitorCog, FolderTree, Settings } from '@lucide/svelte';
  import { tabsStore } from '../stores/tabs.svelte';
  import { settings } from '../stores/settings.svelte';

  // Pointer-based reordering (HTML5 drag-and-drop is unreliable once the webview's
  // OS file-drop handling is enabled).
  let drag = $state<{ from: number; over: number; startX: number; moving: boolean } | null>(null);
  let strip: HTMLDivElement;

  function down(e: PointerEvent, i: number) {
    if (e.button !== 0 || (e.target as HTMLElement).closest('.close')) return;
    drag = { from: i, over: i, startX: e.clientX, moving: false };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!drag) return;
    if (!drag.moving && Math.abs(e.clientX - drag.startX) < 6) return;
    drag.moving = true;
    const tabs = [...strip.querySelectorAll<HTMLElement>('[role=tab]')];
    const i = tabs.findIndex((t) => {
      const r = t.getBoundingClientRect();
      return e.clientX >= r.left && e.clientX <= r.right;
    });
    if (i >= 0) drag.over = i;
  }
  function up() {
    if (drag?.moving) tabsStore.move(drag.from, drag.over);
    drag = null;
  }
</script>

<div class="flex h-10 items-stretch border-b border-line bg-surface" role="tablist" aria-label="Sessions">
  <div
    class="tab home mt-1.5 ml-1.5"
    class:active={tabsStore.homeActive}
    data-home
    role="tab"
    tabindex="0"
    aria-selected={tabsStore.homeActive}
    title="Hosts (Alt+0)"
    onclick={() => tabsStore.showHome()}
    onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && tabsStore.showHome()}
  >
    <LayoutGrid size={15} />
    <span>Hosts</span>
  </div>
  <div class="flex min-w-0 flex-1 items-stretch gap-0.5 overflow-x-auto pt-1.5" bind:this={strip}>
    {#each tabsStore.tabs as t, i (t.id)}
      <div
        class="tab"
        class:active={t.id === tabsStore.activeId}
        class:over={drag?.moving && drag.over === i && drag.from !== i}
        role="tab"
        tabindex="0"
        aria-selected={t.id === tabsStore.activeId}
        onpointerdown={(e) => down(e, i)}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={() => (drag = null)}
        onclick={() => (tabsStore.activeId = t.id)}
        onauxclick={(e) => e.button === 1 && tabsStore.close(t.id)}
        onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (tabsStore.activeId = t.id)}
      >
        <span class="status {t.status}" title={t.status}></span>
        <span class="truncate">{t.title}</span>
        <button
          class="icon-btn close"
          aria-label="Close {t.title}"
          onclick={(e) => {
            e.stopPropagation();
            tabsStore.close(t.id);
          }}
        >
          <X size={13} />
        </button>
      </div>
    {/each}
  </div>
  <button
    class="icon-btn my-1.5"
    title="Toggle file browser (Ctrl+Shift+F)"
    aria-label="Toggle file browser"
    aria-pressed={tabsStore.active?.sftpOpen ?? false}
    disabled={!tabsStore.active}
    onclick={() => tabsStore.toggleSftp()}
  >
    <FolderTree size={16} />
  </button>
  <button
    class="icon-btn my-1.5"
    title="Settings (Ctrl+,)"
    aria-label="Settings"
    onclick={() => (settings.settingsOpen = true)}
  >
    <Settings size={16} />
  </button>
  <button
    class="icon-btn m-1.5"
    title="Theme: {settings.theme} (click to change)"
    aria-label="Change theme, current {settings.theme}"
    onclick={() => settings.cycleTheme()}
  >
    {#if settings.theme === 'system'}<MonitorCog size={16} />{:else if settings.theme === 'light'}<Sun
        size={16}
      />{:else}<Moon size={16} />{/if}
  </button>
</div>

<style>
  .tab {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 120px;
    max-width: 220px;
    padding: 0 6px 0 12px;
    border-radius: 8px 8px 0 0;
    color: var(--muted);
    cursor: pointer;
    border: 1px solid transparent;
    border-bottom: 0;
    transition:
      background var(--dur) ease-out,
      color var(--dur) ease-out;
  }
  .tab.home {
    min-width: 0;
    padding: 0 14px 0 12px;
    flex: none;
  }
  .tab:hover {
    background: var(--surface-2);
    color: var(--fg);
  }
  .tab.active {
    background: var(--bg);
    color: var(--fg);
    border-color: var(--line);
    margin-bottom: -1px;
  }
  .tab.over {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .close {
    margin-left: auto;
    opacity: 0;
  }
  .tab:hover .close,
  .tab.active .close,
  .close:focus-visible {
    opacity: 1;
  }
  .status {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
    background: var(--muted);
  }
  .status.connected {
    background: var(--ok);
  }
  .status.connecting,
  .status.authenticating {
    background: var(--warn);
  }
  .status.disconnected {
    background: var(--danger);
  }
</style>

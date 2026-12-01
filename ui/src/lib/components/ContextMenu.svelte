<script lang="ts">
  import { onMount } from 'svelte';
  export interface MenuItem {
    label: string;
    action: () => void;
    disabled?: boolean;
    danger?: boolean;
    separator?: boolean;
  }
  let { x, y, items, onclose }: { x: number; y: number; items: MenuItem[]; onclose: () => void } = $props();
  let el: HTMLDivElement;
  let pos = $state({ left: 0, top: 0 });

  onMount(() => {
    // Keep the menu inside the viewport.
    const r = el.getBoundingClientRect();
    pos = { left: Math.min(x, window.innerWidth - r.width - 8), top: Math.min(y, window.innerHeight - r.height - 8) };
    el.querySelector<HTMLElement>('button:not(:disabled)')?.focus();
  });

  function onkey(e: KeyboardEvent) {
    const bs = [...el.querySelectorAll<HTMLElement>('button:not(:disabled)')];
    const i = bs.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'Escape') onclose();
    else if (e.key === 'ArrowDown') {
      e.preventDefault();
      bs[(i + 1) % bs.length]?.focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      bs[(i - 1 + bs.length) % bs.length]?.focus();
    }
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (!el?.contains(e.target as Node)) onclose();
  }}
  onblur={onclose}
/>

<div
  class="menu"
  role="menu"
  tabindex="-1"
  bind:this={el}
  style:left="{pos.left}px"
  style:top="{pos.top}px"
  onkeydown={onkey}
>
  {#each items as it}
    {#if it.separator}<hr />{:else}
      <button
        role="menuitem"
        class:danger={it.danger}
        disabled={it.disabled}
        onclick={() => {
          onclose();
          it.action();
        }}
      >
        {it.label}
      </button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 70;
    min-width: 180px;
    padding: 4px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
    animation: pop var(--dur) ease-out;
  }
  button {
    display: block;
    width: 100%;
    text-align: left;
    padding: 6px 10px;
    border: 0;
    background: none;
    color: var(--fg);
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--surface-2);
    outline: none;
  }
  button:disabled {
    color: var(--muted);
    opacity: 0.6;
    cursor: default;
  }
  button.danger {
    color: var(--danger);
  }
  hr {
    border: 0;
    border-top: 1px solid var(--line);
    margin: 4px 0;
  }
</style>

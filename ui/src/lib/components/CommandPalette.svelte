<script lang="ts">
  import { fuzzyBest } from '../util/fuzzy';

  export interface PaletteAction {
    id: string;
    label: string;
    hint?: string;
    run: () => void;
  }

  let { actions, onclose }: { actions: PaletteAction[]; onclose: () => void } = $props();
  let query = $state('');
  let index = $state(0);
  let input: HTMLInputElement;
  let list: HTMLDivElement;

  const results = $derived(
    query.trim()
      ? actions
          .map((a) => ({ a, s: fuzzyBest(query.trim(), [a.label, a.hint ?? '']) }))
          .filter((x): x is { a: PaletteAction; s: number } => x.s !== null)
          .sort((x, y) => y.s - x.s)
          .map((x) => x.a)
      : actions,
  );

  $effect(() => {
    input?.focus();
  });
  $effect(() => {
    void results;
    index = 0;
  });
  $effect(() => {
    list?.querySelector<HTMLElement>(`[data-i="${index}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  function run(a: PaletteAction | undefined) {
    if (!a) return;
    onclose();
    // let the palette unmount before the action opens its own dialog/focus
    setTimeout(a.run, 0);
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      onclose();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      index = Math.min(index + 1, results.length - 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      index = Math.max(index - 1, 0);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      run(results[index]);
    }
  }
</script>

<div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onclose()}>
  <div class="box" role="dialog" aria-modal="true" aria-label="Command palette" tabindex="-1" onkeydown={onkey}>
    <input
      bind:this={input}
      class="q"
      placeholder="Type a command or host…"
      aria-label="Command"
      bind:value={query}
      role="combobox"
      aria-expanded="true"
      aria-controls="palette-list"
      aria-activedescendant="pal-{index}"
    />
    <div class="list" id="palette-list" role="listbox" bind:this={list}>
      {#each results as a, i (a.id)}
        <div
          id="pal-{i}"
          data-i={i}
          class="item"
          class:sel={i === index}
          role="option"
          aria-selected={i === index}
          tabindex="-1"
          onpointermove={() => (index = i)}
          onclick={() => run(a)}
          onkeydown={() => {}}
        >
          <span class="truncate">{a.label}</span>
          {#if a.hint}<span class="hint truncate">{a.hint}</span>{/if}
        </div>
      {:else}
        <p class="empty">No matching commands.</p>
      {/each}
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.4);
    z-index: 60;
    display: flex;
    justify-content: center;
    padding-top: 14vh;
    animation: fade var(--dur) ease-out;
  }
  .box {
    width: min(560px, 94vw);
    height: fit-content;
    max-height: 60vh;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: var(--shadow);
    overflow: hidden;
    animation: pop var(--dur) ease-out;
  }
  .q {
    padding: 14px 16px;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: transparent;
    color: var(--fg);
    font-size: 15px;
    outline: none;
  }
  .list {
    overflow-y: auto;
    padding: 6px;
  }
  .item {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .item.sel {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .hint {
    color: var(--muted);
    font-size: 12px;
  }
  .empty {
    margin: 0;
    padding: 16px;
    text-align: center;
    color: var(--muted);
  }
</style>

<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    title,
    onclose,
    danger = false,
    width = 480,
    children,
  }: { title: string; onclose?: () => void; danger?: boolean; width?: number; children: Snippet } = $props();

  let panel: HTMLDivElement;

  // Keyboard-operable: Escape closes, Tab is trapped inside the dialog.
  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape' && onclose) {
      e.stopPropagation();
      onclose();
    } else if (e.key === 'Tab') {
      const f = [
        ...panel.querySelectorAll<HTMLElement>(
          'button, input, select, textarea, a[href], [tabindex]:not([tabindex="-1"])',
        ),
      ].filter((x) => !x.hasAttribute('disabled') && x.offsetParent !== null);
      if (!f.length) return;
      const first = f[0],
        last = f[f.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }
</script>

<div class="overlay" role="presentation" onkeydown={onkey}>
  <div
    class="panel"
    class:danger
    style:width="min({width}px, 94vw)"
    role="dialog"
    aria-modal="true"
    aria-label={title}
    bind:this={panel}
  >
    <h2>{title}</h2>
    {@render children()}
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.5);
    display: grid;
    place-items: center;
    z-index: 50;
    animation: fade var(--dur) ease-out;
  }
  .panel {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 20px;
    display: grid;
    gap: 14px;
    box-shadow: var(--shadow);
    max-height: 92vh;
    overflow: auto;
    animation: pop var(--dur) ease-out;
  }
  .panel.danger {
    border-color: var(--danger);
    box-shadow:
      0 0 0 2px color-mix(in srgb, var(--danger) 40%, transparent),
      var(--shadow);
  }
  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 650;
  }
  .panel.danger h2 {
    color: var(--danger);
  }
</style>

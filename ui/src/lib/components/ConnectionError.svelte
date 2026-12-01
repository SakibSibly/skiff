<script lang="ts">
  import { TriangleAlert, RotateCw, Pencil, X } from '@lucide/svelte';
  import { friendlyError } from '../util/errors';

  let {
    code,
    message,
    target,
    onretry,
    onedit,
    onclose,
  }: {
    code: string;
    message: string;
    target: string;
    onretry: () => void;
    onedit?: () => void;
    onclose: () => void;
  } = $props();
  const f = $derived(friendlyError(code, message, target));
</script>

<div class="absolute inset-0 z-10 grid place-items-center p-6">
  <div class="card" role="alert">
    <TriangleAlert size={28} class="text-danger" />
    <h2>{f.title}</h2>
    <p class="detail">{f.detail}</p>
    <p class="hint">{f.hint}</p>
    <div class="flex flex-wrap justify-center gap-2">
      <button class="btn btn-primary" onclick={onretry}><RotateCw size={14} /> Try again</button>
      {#if onedit}<button class="btn" onclick={onedit}><Pencil size={14} /> Edit host</button>{/if}
      <button class="btn" onclick={onclose}><X size={14} /> Close tab</button>
    </div>
  </div>
</div>

<style>
  .card {
    display: grid;
    justify-items: center;
    gap: 10px;
    max-width: 460px;
    padding: 24px;
    text-align: center;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: var(--shadow);
  }
  h2 {
    margin: 0;
    font-size: 17px;
  }
  p {
    margin: 0;
    line-height: 1.45;
  }
  .detail {
    color: var(--fg);
    font-family: ui-monospace, monospace;
    font-size: 13px;
    word-break: break-word;
    opacity: 0.85;
  }
  .hint {
    color: var(--muted);
  }
</style>

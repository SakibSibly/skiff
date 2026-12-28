<script lang="ts">
  import { Server } from '@lucide/svelte';
  import { OS_BY_ID } from '../theme/os-icons';

  let {
    os = null,
    size = 36,
    letter = '',
    color = 'var(--muted)',
    dim = false,
  }: {
    os?: string | null;
    size?: number;
    /** Shown on the tile when the OS is unknown; without it a generic server glyph is used. */
    letter?: string;
    /** Tile colour for the unknown-OS case. */
    color?: string;
    dim?: boolean;
  } = $props();

  const info = $derived(os ? OS_BY_ID[os] : undefined);
</script>

<span
  class="badge"
  class:dim
  style:width="{size}px"
  style:height="{size}px"
  style:border-radius="{Math.round(size / 4)}px"
  style:background={info ? info.color : color}
  style:color={info ? info.fg : '#fff'}
  style:font-size="{Math.round(size * 0.45)}px"
  title={info?.label}
>
  {#if info}
    <svg width={Math.round(size * 0.62)} height={Math.round(size * 0.62)} fill="currentColor" aria-hidden="true">
      <use href="#os-{info.id}" />
    </svg>
  {:else if letter}
    {letter.trim().charAt(0).toUpperCase()}
  {:else}
    <Server size={Math.round(size * 0.58)} aria-hidden="true" />
  {/if}
</span>

<style>
  .badge {
    flex: none;
    display: inline-grid;
    place-items: center;
    font-weight: 600;
    transition: opacity var(--dur) ease-out;
  }
  .badge.dim {
    opacity: 0.45;
  }
</style>

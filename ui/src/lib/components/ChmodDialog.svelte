<script lang="ts">
  import Modal from './Modal.svelte';
  import { parseOctal } from '../util/format';
  let {
    name,
    mode,
    onsubmit,
    oncancel,
  }: { name: string; mode: number | null; onsubmit: (m: number) => void; oncancel: () => void } = $props();

  // svelte-ignore state_referenced_locally
  let text = $state(((mode ?? 0o644) & 0o7777).toString(8).padStart(3, '0'));
  const value = $derived(parseOctal(text));
  const classes = ['Owner', 'Group', 'Others'];
  const bits = [
    ['Read', 4],
    ['Write', 2],
    ['Execute', 1],
  ] as const;

  function digit(i: number) {
    const m = value ?? 0;
    return (m >> ((2 - i) * 3)) & 7;
  }
  function toggle(i: number, bit: number) {
    const m = value ?? 0;
    const shift = (2 - i) * 3;
    text = (m ^ (bit << shift)).toString(8).padStart(3, '0');
  }
</script>

<Modal title="Permissions" onclose={oncancel} width={400}>
  <form
    class="grid gap-3"
    onsubmit={(e) => {
      e.preventDefault();
      if (value !== null) onsubmit(value);
    }}
  >
    <p class="m-0 truncate text-muted" title={name}>{name}</p>
    <table class="perm">
      <thead>
        <tr>
          <th></th>{#each bits as [b]}<th>{b}</th>{/each}
        </tr>
      </thead>
      <tbody>
        {#each classes as c, i}
          <tr>
            <th scope="row">{c}</th>
            {#each bits as [b, bit]}
              <td>
                <input
                  type="checkbox"
                  aria-label="{c} {b}"
                  checked={(digit(i) & bit) !== 0}
                  onchange={() => toggle(i, bit)}
                />
              </td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
    <label class="label">
      Octal mode
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="input"
        bind:value={text}
        maxlength="4"
        autofocus
        aria-invalid={value === null}
        inputmode="numeric"
      />
      {#if value === null}<span class="text-danger text-[13px]">Enter 3–4 octal digits (0–7), e.g. 755</span>{/if}
    </label>
    <div class="flex justify-end gap-2">
      <button type="button" class="btn" onclick={oncancel}>Cancel</button>
      <button class="btn btn-primary" disabled={value === null}>Apply</button>
    </div>
  </form>
</Modal>

<style>
  .perm {
    border-collapse: collapse;
    width: 100%;
  }
  th,
  td {
    padding: 4px 8px;
    text-align: center;
    font-weight: 500;
    color: var(--muted);
  }
  th[scope='row'] {
    text-align: left;
    color: var(--fg);
  }
  td {
    color: var(--fg);
  }
</style>

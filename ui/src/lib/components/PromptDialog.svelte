<script lang="ts">
  import Modal from './Modal.svelte';
  let {
    title,
    label,
    initial = '',
    submitLabel = 'Save',
    onsubmit,
    oncancel,
  }: {
    title: string;
    label: string;
    initial?: string;
    submitLabel?: string;
    onsubmit: (v: string) => void;
    oncancel: () => void;
  } = $props();
  // svelte-ignore state_referenced_locally
  let value = $state(initial);
</script>

<Modal {title} onclose={oncancel} width={380}>
  <form
    class="grid gap-3"
    onsubmit={(e) => {
      e.preventDefault();
      if (value.trim()) onsubmit(value.trim());
    }}
  >
    <label class="label">
      {label}
      <!-- svelte-ignore a11y_autofocus -->
      <input class="input" bind:value autofocus />
    </label>
    <div class="flex justify-end gap-2">
      <button type="button" class="btn" onclick={oncancel}>Cancel</button>
      <button class="btn btn-primary" disabled={!value.trim()}>{submitLabel}</button>
    </div>
  </form>
</Modal>

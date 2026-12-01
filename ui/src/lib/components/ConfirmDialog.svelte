<script lang="ts">
  import Modal from './Modal.svelte';
  let {
    title,
    message,
    confirmLabel = 'Delete',
    onconfirm,
    oncancel,
  }: { title: string; message: string; confirmLabel?: string; onconfirm: () => void; oncancel: () => void } = $props();
</script>

<Modal {title} onclose={oncancel} width={420}>
  <p class="m-0 text-muted">{message}</p>
  <div class="flex justify-end gap-2">
    <!-- svelte-ignore a11y_autofocus -->
    <button class="btn" autofocus onclick={oncancel}>Cancel</button>
    <button class="btn btn-danger" onclick={onconfirm}>{confirmLabel}</button>
  </div>
</Modal>

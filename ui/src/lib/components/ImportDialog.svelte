<script lang="ts">
  import Modal from './Modal.svelte';
  import { importSshConfig, type ImportReport } from '../api/hosts';

  let { onclose, ondone }: { onclose: () => void; ondone: () => void } = $props();
  let path = $state('~/.ssh/config');
  let report = $state<ImportReport | null>(null);
  let error = $state('');
  let busy = $state(false);

  async function run() {
    busy = true;
    error = '';
    try {
      report = await importSshConfig(path.trim() || undefined);
      ondone();
    } catch (e) {
      error = (e as { message?: string })?.message ?? String(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Import from ssh config" {onclose} width={520}>
  {#if !report}
    <p class="m-0 text-muted">
      Reads simple <code>Host</code> blocks (HostName, User, Port, IdentityFile, ProxyJump). Wildcards and
      <code>Match</code> blocks are skipped. Your config file is never modified.
    </p>
    <label class="label">
      Config file
      <!-- svelte-ignore a11y_autofocus -->
      <input class="input" bind:value={path} autofocus />
    </label>
    {#if error}<p class="m-0 text-danger" role="alert">{error}</p>{/if}
    <div class="flex justify-end gap-2">
      <button class="btn" onclick={onclose}>Cancel</button>
      <button class="btn btn-primary" disabled={busy} onclick={run}>Import</button>
    </div>
  {:else}
    <div class="grid gap-3">
      <div>
        <b>{report.created.length}</b> created · <b>{report.skipped.length}</b> skipped ·
        <b>{report.warnings.length}</b> warnings
      </div>
      {#if report.created.length}
        <section>
          <h3>Created</h3>
          <p class="m-0 text-muted">{report.created.join(', ')}</p>
        </section>
      {/if}
      {#if report.skipped.length}
        <section>
          <h3>Skipped</h3>
          <ul>
            {#each report.skipped as s}<li><b>{s.label}</b> — {s.reason}</li>{/each}
          </ul>
        </section>
      {/if}
      {#if report.warnings.length}
        <section>
          <h3>Warnings</h3>
          <ul>
            {#each report.warnings as w}<li>{w}</li>{/each}
          </ul>
        </section>
      {/if}
    </div>
    <div class="flex justify-end"><button class="btn btn-primary" onclick={onclose}>Done</button></div>
  {/if}
</Modal>

<style>
  h3 {
    margin: 0 0 4px;
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  ul {
    margin: 0;
    padding-left: 18px;
    display: grid;
    gap: 2px;
    max-height: 160px;
    overflow: auto;
  }
  code {
    background: var(--surface-2);
    padding: 0 4px;
    border-radius: 4px;
  }
</style>

<script lang="ts">
  import { OS_LIST } from '../theme/os-icons';
</script>

<!-- One shared sprite for the whole app: every badge references an icon with <use>, so each adds one tiny element. -->
<svg width="0" height="0" style="position: absolute" aria-hidden="true">
  {#each OS_LIST as o (o.id)}
    <symbol id="os-{o.id}" viewBox="0 0 24 24"><path d={o.path} /></symbol>
  {/each}
</svg>

<script lang="ts">
  import { onMount } from 'svelte';
  import Modal from './Modal.svelte';
  import NumField from './NumField.svelte';
  import { settings, UI_SCALES, type ThemePref, type CursorStyle } from '../stores/settings.svelte';
  import { SCHEMES, schemeTheme } from '../theme/schemes';
  import { installedMonoFonts } from '../theme/fonts';

  let { onclose }: { onclose: () => void } = $props();
  let fonts = $state<string[]>([]);
  onMount(() => (fonts = installedMonoFonts()));

  const t = $derived(settings.terminal);
  const preview = $derived(schemeTheme(t.scheme, settings.resolved === 'dark'));
  const THEMES: [ThemePref, string][] = [
    ['system', 'System'],
    ['light', 'Light'],
    ['dark', 'Dark'],
  ];
  const CURSORS: CursorStyle[] = ['block', 'bar', 'underline'];
  const ansi = ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white'] as const;
</script>

<Modal title="Settings" {onclose} width={560}>
  <div class="grid gap-5">
    <section>
      <h3>Appearance</h3>
      <div class="mb-3 flex flex-wrap items-center gap-3">
        <span class="text-muted">Interface size</span>
        <button
          class="btn"
          aria-label="Smaller interface"
          disabled={settings.uiScale <= UI_SCALES.min}
          onclick={() => settings.setUiScale(settings.uiScale - UI_SCALES.step)}
        >
          A−
        </button>
        <output class="min-w-[4ch] text-center font-semibold" aria-live="polite">
          {Math.round(settings.uiScale * 100)}%
        </output>
        <button
          class="btn"
          aria-label="Larger interface"
          disabled={settings.uiScale >= UI_SCALES.max}
          onclick={() => settings.setUiScale(settings.uiScale + UI_SCALES.step)}
        >
          A+
        </button>
        <button class="btn btn-ghost" onclick={() => settings.setUiScale(1)}>Reset</button>
      </div>
      <div class="seg" role="radiogroup" aria-label="App theme">
        {#each THEMES as [v, label]}
          <button
            class="segbtn"
            class:on={settings.theme === v}
            role="radio"
            aria-checked={settings.theme === v}
            onclick={() => settings.setTheme(v)}
          >
            {label}
          </button>
        {/each}
      </div>
    </section>

    <section>
      <h3>Terminal colors</h3>
      <div class="schemes" role="radiogroup" aria-label="Terminal color scheme">
        {#each SCHEMES as s (s.id)}
          {@const th = schemeTheme(s.id, settings.resolved === 'dark')}
          <button
            class="scheme"
            class:on={t.scheme === s.id}
            role="radio"
            aria-checked={t.scheme === s.id}
            onclick={() => settings.updateTerminal({ scheme: s.id })}
          >
            <span class="swatch" style:background={th.background}>
              {#each ansi.slice(1, 7) as c}<i style:background={th[c]}></i>{/each}
            </span>
            <span class="sname">{s.name}</span>
          </button>
        {/each}
      </div>
      <div
        class="preview"
        style:background={preview.background}
        style:color={preview.foreground}
        style:font-family={t.fontFamily || 'monospace'}
        style:font-size="{t.fontSize}px"
        style:line-height={t.lineHeight}
        aria-hidden="true"
      >
        <span style:color={preview.green}>user@host</span>:<span style:color={preview.blue}>~/projects</span>$ ls
        --color<br />
        <span style:color={preview.blue}>src</span> <span style:color={preview.green}>run.sh</span>
        <span style:color={preview.red}>error.log</span> <span style:color={preview.yellow}>notes.txt</span>
      </div>
    </section>

    <section class="grid gap-3">
      <h3>Font and cursor</h3>
      <div class="grid grid-cols-[1fr_96px_96px] gap-3">
        <label class="label">
          Font family
          <input
            class="input"
            list="mono-fonts"
            placeholder="JetBrains Mono, Fira Code…"
            value={t.fontFamily}
            oninput={(e) => settings.updateTerminal({ fontFamily: e.currentTarget.value })}
          />
          <datalist id="mono-fonts">
            {#each fonts as f}<option value={f}></option>{/each}
          </datalist>
        </label>
        <NumField
          label="Size"
          min={8}
          max={32}
          value={t.fontSize}
          onchange={(n) => settings.updateTerminal({ fontSize: Math.round(n) })}
        />
        <NumField
          label="Line height"
          min={1}
          max={2}
          step={0.05}
          value={t.lineHeight}
          onchange={(n) => settings.updateTerminal({ lineHeight: n })}
        />
      </div>
      {#if fonts.length}<p class="m-0 text-[13px] text-muted">
          Installed monospace fonts found: {fonts.join(', ')}. Leave empty for the default stack.
        </p>
      {:else}<p class="m-0 text-[13px] text-muted">Leave empty for the default monospace stack.</p>{/if}
      <div class="grid grid-cols-2 gap-3">
        <div class="label">
          Cursor
          <div class="seg" role="radiogroup" aria-label="Cursor style">
            {#each CURSORS as c}
              <button
                class="segbtn"
                class:on={t.cursorStyle === c}
                role="radio"
                aria-checked={t.cursorStyle === c}
                onclick={() => settings.updateTerminal({ cursorStyle: c })}
              >
                {c}
              </button>
            {/each}
          </div>
        </div>
        <NumField
          label="Scrollback (lines)"
          min={1000}
          max={100000}
          step={1000}
          value={t.scrollback}
          onchange={(n) => settings.updateTerminal({ scrollback: Math.round(n) })}
        />
      </div>
      <label class="flex items-center gap-2">
        <input
          type="checkbox"
          checked={t.highlight.enabled}
          onchange={(e) => settings.updateTerminal({ highlight: { enabled: e.currentTarget.checked } })}
        /> Colour prompts and keywords with the scheme (even if the server sends no colours)
      </label>
      <label class="flex items-center gap-2">
        <input
          type="checkbox"
          checked={t.cursorBlink}
          onchange={(e) => settings.updateTerminal({ cursorBlink: e.currentTarget.checked })}
        /> Blinking cursor
      </label>
      <label class="flex items-center gap-2">
        <input
          type="checkbox"
          checked={t.copyOnSelect}
          onchange={(e) => settings.updateTerminal({ copyOnSelect: e.currentTarget.checked })}
        /> Copy text to the clipboard when selected
      </label>
      <p class="m-0 text-[13px] text-muted">
        Zoom the terminal with Ctrl+= / Ctrl+- / Ctrl+0 or Ctrl+mouse wheel. Copy with Ctrl+Shift+C, paste with
        Ctrl+Shift+V. Changes apply immediately and are saved automatically; scrollback applies to new sessions.
      </p>
    </section>

    <div class="flex justify-between">
      <button class="btn" onclick={() => settings.resetTerminal()}>Reset terminal settings</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn btn-primary" autofocus onclick={onclose}>Done</button>
    </div>
  </div>
</Modal>

<style>
  h3 {
    margin: 0 0 8px;
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
  }
  .seg {
    display: inline-flex;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }
  .segbtn {
    padding: 5px 14px;
    background: var(--surface);
    border: 0;
    border-right: 1px solid var(--line);
    color: var(--fg);
    cursor: pointer;
    text-transform: capitalize;
  }
  .segbtn:last-child {
    border-right: 0;
  }
  .segbtn.on {
    background: var(--accent);
    color: var(--accent-fg);
    font-weight: 600;
  }
  .schemes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 8px;
  }
  .scheme {
    display: grid;
    gap: 6px;
    padding: 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--fg);
    cursor: pointer;
    text-align: left;
  }
  .scheme.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .swatch {
    display: flex;
    gap: 3px;
    padding: 6px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
  }
  .swatch i {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    display: block;
  }
  .sname {
    font-size: 13px;
  }
  .preview {
    margin-top: 10px;
    padding: 10px 12px;
    border-radius: var(--radius);
    border: 1px solid var(--line);
    white-space: pre-wrap;
  }
</style>

<script lang="ts">
  // Number input that applies valid values live while typing but never rewrites what the user is typing.
  let {
    value,
    min,
    max,
    step = 1,
    label,
    onchange,
  }: {
    value: number;
    min: number;
    max: number;
    step?: number;
    label: string;
    onchange: (n: number) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let text = $state(String(value));
  let focused = $state(false);

  $effect(() => {
    const v = value;
    if (!focused) text = String(v);
  });

  function oninput(e: Event & { currentTarget: HTMLInputElement }) {
    text = e.currentTarget.value;
    const n = Number(text);
    if (text.trim() !== '' && Number.isFinite(n) && n >= min && n <= max) onchange(n);
  }
</script>

<label class="label">
  {label}
  <input
    class="input"
    type="number"
    {min}
    {max}
    {step}
    value={text}
    aria-invalid={text.trim() === '' || !(Number(text) >= min && Number(text) <= max)}
    onfocus={() => (focused = true)}
    onblur={() => {
      focused = false;
      text = String(value);
    }}
    {oninput}
  />
</label>

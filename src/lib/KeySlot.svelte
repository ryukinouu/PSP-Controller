<script lang="ts" module>
  // One slot at a time waits for a key.
  let waiting = $state<symbol | null>(null)
</script>

<script lang="ts">
  // What a PSP button presses: click it, then press the key (any key the app can press, Esc
  // too), or pick a mouse button, the wheel, a button of the virtual Xbox controller, or
  // nothing.
  import { keyFromEvent, keyLabel } from './format.ts'
  import { app } from './store.svelte.ts'

  let { value, onchange, label }: { value: string; onchange: (code: string) => void; label: string } = $props()

  const me = Symbol()
  const keys = $derived(app.setup?.keys ?? [])
  const mouse = $derived(keys.filter((k) => k.group === 'mouse'))
  const pad = $derived(keys.filter((k) => k.group === 'pad'))
  const listening = $derived(waiting === me)

  function begin() {
    waiting = listening ? null : me
  }

  function pick(code: string) {
    waiting = null
    if (code !== value) onchange(code)
  }

  function onkeydown(e: KeyboardEvent) {
    if (!listening) return
    e.preventDefault()
    e.stopPropagation()
    const code = keyFromEvent(e, keys)
    if (code) pick(code)
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

<div class="slot">
  <button class="key" class:listening class:none={!value} aria-label="{label}: {keyLabel(value, keys)}" onclick={begin}>
    {listening ? 'Press a key' : keyLabel(value, keys)}
  </button>
  {#if listening}
    <div class="more">
      {#each mouse as m (m.code)}
        <button class="btn btn-quiet btn-s" onclick={() => pick(m.code)}>{m.label}</button>
      {/each}
      <select class="choice pad" aria-label="A button of the virtual Xbox controller" onchange={(e) => e.currentTarget.value && pick(e.currentTarget.value)}>
        <option value="">Xbox controller…</option>
        {#each pad as p (p.code)}
          <option value={p.code}>{p.label}</option>
        {/each}
      </select>
      <button class="btn btn-quiet btn-s" onclick={() => pick('')}>Nothing</button>
      <button class="btn btn-quiet btn-s" onclick={() => (waiting = null)}>Cancel</button>
    </div>
  {/if}
</div>

<style>
  .slot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .key {
    min-width: 76px;
    height: 28px;
    padding: 0 10px;
    border: 1px solid var(--line-2);
    border-bottom-width: 2px;
    border-radius: 7px;
    background: var(--ink-3);
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
  }
  .key:hover {
    border-color: color-mix(in oklab, var(--accent), transparent 50%);
  }
  .key.none {
    color: var(--text-3);
    font-weight: 500;
  }
  .key.listening {
    border-color: var(--accent);
    background: color-mix(in oklab, var(--accent), transparent 85%);
    color: var(--accent);
    animation: pulse 1.2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      background: color-mix(in oklab, var(--accent), transparent 72%);
    }
  }
  .more {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
  }
  .pad {
    height: 26px;
    font-size: 12.5px;
  }
</style>

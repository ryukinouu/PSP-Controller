<script lang="ts">
  // The PSP, drawn: its buttons light up as they are pressed on the PSP, its stick moves, and
  // beside each button is the key it presses in the profile in use (lit while that key is
  // held on the PC). The screen in the middle is what the PSP shows. In the demo the buttons
  // can be pressed with the mouse.
  import { demoButton, demoStick } from './api.ts'
  import { keyLabel, stickModeLabel, stickVector } from './format.ts'
  import Screen from './Screen.svelte'
  import { app, currentProfile } from './store.svelte.ts'
  import { BTN, INPUT_MENU, type StickMode } from './types.ts'

  const s = $derived(app.status)
  const profile = $derived(currentProfile())
  const keys = $derived(app.setup?.keys ?? [])
  const demo = $derived(!!app.setup?.demo)
  const buttons = $derived(s?.input.buttons ?? 0)
  const held = $derived(new Set(s?.heldKeys ?? []))
  const menu = $derived(!!s && (s.input.flags & INPUT_MENU) !== 0)
  const stick = $derived(stickVector(s?.input.lx ?? 128, s?.input.ly ?? 128))

  const on = (name: string) => (buttons & BTN[name]) !== 0

  // Where each key label sits, in the drawing's 960 × 420.
  const CHIPS: Record<string, [number, number]> = {
    l: [170, 12],
    r: [790, 12],
    up: [140, 102],
    down: [140, 220],
    left: [64, 161],
    right: [216, 161],
    triangle: [830, 92],
    cross: [830, 250],
    square: [740, 170],
    circle: [920, 170],
    select: [618, 404],
    start: [690, 404],
  }

  function stickLabel(): string {
    if (!profile) return ''
    const main = modeLabel(profile.stick)
    return profile.selectStick ? `${main} · SELECT: ${modeLabel(profile.selectStick)}` : main
  }
  function modeLabel(mode: StickMode): string {
    if (mode !== 'keys' || !profile) return stickModeLabel(mode)
    const [u, d, l, r] = profile.stickKeys.map((k) => keyLabel(k, keys))
    if (u === 'W' && d === 'S' && l === 'A' && r === 'D') return 'WASD'
    if (u === '↑' && d === '↓' && l === '←' && r === '→') return 'Arrows'
    return `${u} ${l} ${d} ${r}`
  }
  const stickHeld = $derived(!!profile && profile.stick === 'keys' && profile.stickKeys.some((k) => held.has(k)))

  // One after the other, so a quick press and release never arrive the other way round.
  let queue: Promise<unknown> = Promise.resolve()
  function press(name: string, down: boolean) {
    if (demo) queue = queue.then(() => demoButton(name, down)).catch(() => {})
  }

  // The demo's stick: dragged with the mouse, back to the middle when let go.
  let dragging = false
  function stickMove(e: PointerEvent) {
    if (!demo || !dragging) return
    const box = (e.currentTarget as SVGElement).ownerSVGElement!.getBoundingClientRect()
    const scale = 960 / box.width
    const x = ((e.clientX - box.left) * scale - 140) / 30
    const y = ((e.clientY - box.top) * scale - 304) / 30
    const n = Math.max(1, Math.hypot(x, y))
    void demoStick(Math.round(128 + (127 * x) / n), Math.round(128 + (127 * y) / n))
  }
  function stickDown(e: PointerEvent) {
    if (!demo) return
    dragging = true
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    stickMove(e)
  }
  function stickUp() {
    if (!demo) return
    dragging = false
    void demoStick(128, 128)
  }
</script>

{#snippet hit(name: string)}
  {#if demo}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <g class="hit" onpointerdown={() => press(name, true)} onpointerup={() => press(name, false)} onpointerleave={() => on(name) && press(name, false)}>
      <rect x="-24" y="-24" width="48" height="48" fill="transparent" />
    </g>
  {/if}
{/snippet}

<div class="pad" class:demo>
  <svg viewBox="0 0 960 420" aria-label="The PSP's buttons">
    <defs>
      <linearGradient id="body" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#1b1f2b" />
        <stop offset="1" stop-color="#11141c" />
      </linearGradient>
    </defs>
    <!-- shoulders -->
    <path class="part" class:on={on('l')} d="M92 50 Q96 28 130 28 L240 28 Q252 28 252 40 L252 50 Z" />
    <path class="part" class:on={on('r')} d="M868 50 Q864 28 830 28 L720 28 Q708 28 708 40 L708 50 Z" />
    <g transform="translate(170 40)">{@render hit('l')}</g>
    <g transform="translate(790 40)">{@render hit('r')}</g>
    <!-- body -->
    <rect x="40" y="40" width="880" height="350" rx="150" fill="url(#body)" stroke="rgb(255 255 255 / 0.08)" />
    <!-- d-pad -->
    <g transform="translate(140 161)">
      <path class="part" class:on={on('up')} d="M-13 -42 h26 v26 l-13 13 l-13 -13 z" />
      <path class="part" class:on={on('down')} d="M-13 42 h26 v-26 l-13 -13 l-13 13 z" />
      <path class="part" class:on={on('left')} d="M-42 -13 v26 h26 l13 -13 l-13 -13 z" />
      <path class="part" class:on={on('right')} d="M42 -13 v26 h-26 l-13 -13 l13 -13 z" />
      <g transform="translate(0 -28)">{@render hit('up')}</g>
      <g transform="translate(0 28)">{@render hit('down')}</g>
      <g transform="translate(-28 0)">{@render hit('left')}</g>
      <g transform="translate(28 0)">{@render hit('right')}</g>
    </g>
    <!-- stick -->
    <g transform="translate(140 304)">
      <circle r="34" fill="#0b0d13" stroke="rgb(255 255 255 / 0.06)" />
      <circle
        class="nub"
        class:on={stickHeld || Math.hypot(stick[0], stick[1]) > 0.3}
        cx={stick[0] * 12}
        cy={stick[1] * 12}
        r="21"
        onpointerdown={stickDown}
        onpointermove={stickMove}
        onpointerup={stickUp}
        role="presentation"
      />
    </g>
    <!-- face buttons -->
    <g transform="translate(830 170)">
      <g transform="translate(0 -44)">
        <circle class="part" class:on={on('triangle')} r="19" />
        <path class="glyph" d="M0 -8 L8 6 L-8 6 Z" />
        {@render hit('triangle')}
      </g>
      <g transform="translate(44 0)">
        <circle class="part" class:on={on('circle')} r="19" />
        <circle class="glyph" r="8" />
        {@render hit('circle')}
      </g>
      <g transform="translate(0 44)">
        <circle class="part" class:on={on('cross')} r="19" />
        <path class="glyph" d="M-7 -7 L7 7 M7 -7 L-7 7" />
        {@render hit('cross')}
      </g>
      <g transform="translate(-44 0)">
        <circle class="part" class:on={on('square')} r="19" />
        <rect class="glyph" x="-7" y="-7" width="14" height="14" />
        {@render hit('square')}
      </g>
    </g>
    <!-- the row under the screen -->
    <rect class="dim" x="276" y="364" width="44" height="12" rx="6" />
    <text class="small" x="298" y="386">HOME</text>
    <g transform="translate(618 370)">
      <rect class="part" class:on={on('select')} x="-22" y="-6" width="44" height="12" rx="6" />
      <text class="small" x="0" y="16">SELECT</text>
      {@render hit('select')}
    </g>
    <g transform="translate(690 370)">
      <rect class="part" class:on={on('start')} x="-22" y="-6" width="44" height="12" rx="6" />
      <text class="small" x="0" y="16">START</text>
      {@render hit('start')}
    </g>
  </svg>

  <div class="screen-slot"><Screen /></div>

  {#if profile}
    {#each Object.entries(CHIPS) as [name, [x, y]] (name)}
      {@const key = profile.buttons[name] ?? ''}
      <span class="chip" class:none={!key} class:lit={key && held.has(key)} style:left="{(x / 960) * 100}%" style:top="{(y / 420) * 100}%"
        >{keyLabel(key, keys)}</span
      >
    {/each}
    <span class="chip" class:lit={stickHeld} style:left="{(140 / 960) * 100}%" style:top="{(352 / 420) * 100}%">{stickLabel()}</span>
  {/if}

  {#if menu}<span class="menu-note">The PSP's menu is open: its buttons are not sent.</span>{/if}
</div>

<style>
  .pad {
    position: relative;
    width: 960px;
    max-width: 100%;
    aspect-ratio: 960 / 420;
    margin: 0 auto;
  }
  svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  .part {
    fill: #262b3a;
    stroke: rgb(255 255 255 / 0.1);
    stroke-width: 1;
    transition:
      fill 0.06s,
      filter 0.06s;
  }
  .part.on {
    fill: var(--accent);
    stroke: none;
    filter: drop-shadow(0 0 8px color-mix(in oklab, var(--accent), transparent 30%));
  }
  .nub {
    fill: #262b3a;
    stroke: rgb(255 255 255 / 0.1);
  }
  .nub.on {
    fill: color-mix(in oklab, var(--accent), #262b3a 35%);
  }
  .glyph {
    fill: none;
    stroke: var(--text-3);
    stroke-width: 2;
    pointer-events: none;
  }
  .dim {
    fill: #1a1e29;
  }
  .small {
    fill: var(--text-3);
    font-size: 10px;
    font-weight: 650;
    letter-spacing: 0.08em;
    text-anchor: middle;
  }
  .demo .hit,
  .demo .nub {
    cursor: pointer;
  }
  /* The screen, at its own size in a drawing at its own size; smaller when the window is. */
  .screen-slot {
    position: absolute;
    left: 25%;
    top: 18.8%;
    width: 50%;
    aspect-ratio: 480 / 272;
  }
  .chip {
    position: absolute;
    translate: -50% -50%;
    padding: 1px 7px;
    border: 1px solid var(--line-2);
    border-bottom-width: 2px;
    border-radius: 6px;
    background: var(--ink-2);
    color: var(--text-2);
    font-size: 11.5px;
    font-weight: 600;
    line-height: 1.5;
    white-space: nowrap;
    pointer-events: none;
    transition:
      background 0.06s,
      color 0.06s;
  }
  .chip.none {
    color: var(--text-3);
    font-weight: 500;
  }
  .chip.lit {
    border-color: transparent;
    background: var(--accent);
    color: var(--ink-0);
  }
  .menu-note {
    position: absolute;
    bottom: -6px;
    left: 50%;
    translate: -50% 0;
    color: var(--warn);
    font-size: 12.5px;
  }
</style>

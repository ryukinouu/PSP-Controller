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

  // ---- the drawing's layout, in its own units --------------------------------------------------
  // The whole drawing; the PSP-3000's body in the middle, near its own proportions (169 × 71 mm);
  // what each button presses in a column on each side, L and R above, SELECT and START below.
  const VW = 1000
  const VH = 392
  const BX = 150
  const BY = 52
  const BW = 700
  const BH = 300
  // The body's rounded ends: how wide each is, and how square (0.55 would be a half circle).
  const END = BH / 2
  const SQUARE = 0.6
  // The screen, 480 × 272 scaled to the share of the body it has on the PSP.
  const SW = 392
  const SH = (SW * 272) / 480
  const SX = BX + (BW - SW) / 2
  const SY = BY + 24
  // The D-pad and the face buttons sit level; the stick below the D-pad.
  const PAD = { x: BX + 80, y: BY + 100 }
  const FACE = { x: BX + BW - 80, y: BY + 100 }
  const STICK = { x: BX + 80, y: BY + 206 }
  // A D-pad key: from the middle to its end, half its width, the gap in the middle.
  const ARM = 46
  const HALF = 15
  const GAP = 4
  // The face buttons: from the middle of the four, and each one's radius.
  const SPREAD = 33
  const RING = 16
  // The stick: its hollow, and the nub in it.
  const WELL = 24
  const NUB = 16.5
  // The row of small keys under the screen.
  const ROW_Y = BY + 281
  const HOME_X = BX + 186           // under the screen, as far in from its left as START is from its right
  const VOL_X = BX + 246
  const SELECT_X = BX + 464
  const START_X = BX + 514
  // The labels: the columns' inner edges, their rows (the same on both sides), and the rows
  // above and below the PSP.
  const LEFT_COL = BX - 20
  const RIGHT_COL = BX + BW + 20
  const PITCH = 33
  const TOP_ROW = 16
  const BOTTOM_ROW = BY + BH + 26

  type Pt = [number, number]
  const r2 = (n: number) => Math.round(n * 100) / 100

  /** A closed path through the points, each corner rounded by its radius. */
  function rounded(points: Pt[], radii: number[]): string {
    const n = points.length
    let d = ''
    for (let i = 0; i < n; i++) {
      const [px, py] = points[(i + n - 1) % n]
      const [x, y] = points[i]
      const [nx, ny] = points[(i + 1) % n]
      const r = radii[i]
      const a = Math.hypot(px - x, py - y)
      const b = Math.hypot(nx - x, ny - y)
      d += `${i ? 'L' : 'M'}${r2(x + ((px - x) / a) * r)} ${r2(y + ((py - y) / a) * r)}`
      d += `Q${r2(x)} ${r2(y)} ${r2(x + ((nx - x) / b) * r)} ${r2(y + ((ny - y) / b) * r)}`
    }
    return d + 'Z'
  }

  // The body: flat top and bottom, rounded ends.
  const k = SQUARE
  const BODY = [
    `M${BX + END} ${BY}H${BX + BW - END}`,
    `C${BX + BW - END + k * END} ${BY} ${BX + BW} ${BY + BH / 2 - (k * BH) / 2} ${BX + BW} ${BY + BH / 2}`,
    `C${BX + BW} ${BY + BH / 2 + (k * BH) / 2} ${BX + BW - END + k * END} ${BY + BH} ${BX + BW - END} ${BY + BH}`,
    `H${BX + END}`,
    `C${BX + END - k * END} ${BY + BH} ${BX} ${BY + BH / 2 + (k * BH) / 2} ${BX} ${BY + BH / 2}`,
    `C${BX} ${BY + BH / 2 - (k * BH) / 2} ${BX + END - k * END} ${BY} ${BX + END} ${BY}Z`,
  ].join('')

  // L and R follow the body's top corners: the corner's curve from the top's flat part down
  // the end, of which the first part is the button. side: -1 left, 1 right.
  function corner(side: -1 | 1): Pt[] {
    const cx = BX + BW / 2
    const half = BW / 2
    return [
      [cx + side * (half - END), BY],
      [cx + side * (half - END + k * END), BY],
      [cx + side * half, BY + BH / 2 - (k * BH) / 2],
      [cx + side * half, BY + BH / 2],
    ]
  }
  function shoulderPath(side: -1 | 1): string {
    const [p0, p1, p2, p3] = corner(side)
    return `M${p0[0] - side * 14} ${p0[1]}H${p0[0]}C${p1[0]} ${p1[1]} ${p2[0]} ${p2[1]} ${p3[0]} ${p3[1]}`
  }
  /** The top of a shoulder button: where its label's line starts. */
  function shoulderTop(side: -1 | 1): Pt {
    const [p0, p1, p2, p3] = corner(side)
    const t = 0.2
    const u = 1 - t
    const at = (i: 0 | 1) => u * u * u * p0[i] + 3 * u * u * t * p1[i] + 3 * u * t * t * p2[i] + t * t * t * p3[i]
    const slope = (i: 0 | 1) => 3 * (u * u * (p1[i] - p0[i]) + 2 * u * t * (p2[i] - p1[i]) + t * t * (p3[i] - p2[i]))
    const len = Math.hypot(slope(0), slope(1))
    // Out of the body, by the part of the button that shows.
    const out = 9
    return [r2(at(0) + (side * Math.abs(slope(1)) / len) * out), r2(at(1) - (Math.abs(slope(0)) / len) * out)]
  }
  const L_TOP = shoulderTop(-1)
  const R_TOP = shoulderTop(1)

  // A D-pad key, pointing out from the middle.
  const TURN: Record<string, (p: Pt) => Pt> = {
    up: ([x, y]) => [x, y],
    right: ([x, y]) => [-y, x],
    down: ([x, y]) => [-x, -y],
    left: ([x, y]) => [y, -x],
  }
  function dpadKey(dir: string): string {
    const up: Pt[] = [
      [-HALF, -GAP - HALF],
      [-HALF, -ARM],
      [HALF, -ARM],
      [HALF, -GAP - HALF],
      [0, -GAP],
    ]
    return rounded(
      up.map((p) => {
        const [x, y] = TURN[dir](p)
        return [PAD.x + x, PAD.y + y]
      }),
      [3, 5, 5, 3, 2],
    )
  }
  function dpadArrow(dir: string): string {
    const c = -(ARM + GAP + HALF) / 2
    const up: Pt[] = [
      [0, c - 3.5],
      [4, c + 2.5],
      [-4, c + 2.5],
    ]
    const pts = up.map((p) => TURN[dir](p))
    return `M${pts.map(([x, y]) => `${r2(PAD.x + x)} ${r2(PAD.y + y)}`).join('L')}Z`
  }
  // The hollow the D-pad sits in: a cross a little larger than the keys.
  const DPAD_HOLE = 3

  // The face buttons, around their middle.
  const FACE_AT: Record<string, Pt> = {
    triangle: [FACE.x, FACE.y - SPREAD],
    circle: [FACE.x + SPREAD, FACE.y],
    cross: [FACE.x, FACE.y + SPREAD],
    square: [FACE.x - SPREAD, FACE.y],
  }

  // Each label: where it stands (its column's edge, or its middle above and below), and the
  // line from it to its button: the path, and the dot on the button.
  type Label = { x: number; y: number; side: 'left' | 'right' | 'top' | 'bottom-left' | 'bottom-right'; line: string; dot: Pt }
  const lx = LEFT_COL + 7
  const rx = RIGHT_COL - 7
  const elbow = (x0: number, y: number, x1: number, y1: number) => {
    const r = 6
    const dx = Math.sign(x1 - x0)
    const dy = Math.sign(y1 - y)
    return `M${x0} ${y}H${x1 - dx * r}Q${x1} ${y} ${x1} ${y + dy * r}V${y1}`
  }
  const LABELS: Record<string, Label> = {
    l: { x: L_TOP[0], y: TOP_ROW, side: 'top', line: `M${L_TOP[0]} ${L_TOP[1] - 3}V${TOP_ROW + 16}`, dot: L_TOP },
    r: { x: R_TOP[0], y: TOP_ROW, side: 'top', line: `M${R_TOP[0]} ${R_TOP[1] - 3}V${TOP_ROW + 16}`, dot: R_TOP },
    up: { x: LEFT_COL, y: PAD.y - PITCH, side: 'left', line: `M${lx} ${PAD.y - PITCH}H${PAD.x - HALF}`, dot: [PAD.x - HALF, PAD.y - PITCH] },
    left: { x: LEFT_COL, y: PAD.y, side: 'left', line: `M${lx} ${PAD.y}H${PAD.x - ARM}`, dot: [PAD.x - ARM, PAD.y] },
    down: { x: LEFT_COL, y: PAD.y + PITCH, side: 'left', line: `M${lx} ${PAD.y + PITCH}H${PAD.x - HALF}`, dot: [PAD.x - HALF, PAD.y + PITCH] },
    right: {
      x: LEFT_COL,
      y: PAD.y + 2 * PITCH,
      side: 'left',
      line: elbow(lx, PAD.y + 2 * PITCH, PAD.x + ARM - 13, PAD.y + HALF),
      dot: [PAD.x + ARM - 13, PAD.y + HALF],
    },
    triangle: {
      x: RIGHT_COL,
      y: FACE.y - PITCH,
      side: 'right',
      line: `M${rx} ${FACE.y - PITCH}H${FACE.x + RING}`,
      dot: [FACE.x + RING, FACE.y - PITCH],
    },
    circle: { x: RIGHT_COL, y: FACE.y, side: 'right', line: `M${rx} ${FACE.y}H${FACE.x + SPREAD + RING}`, dot: [FACE.x + SPREAD + RING, FACE.y] },
    cross: {
      x: RIGHT_COL,
      y: FACE.y + PITCH,
      side: 'right',
      line: `M${rx} ${FACE.y + PITCH}H${FACE.x + RING}`,
      dot: [FACE.x + RING, FACE.y + PITCH],
    },
    square: {
      x: RIGHT_COL,
      y: FACE.y + 2 * PITCH,
      side: 'right',
      line: elbow(rx, FACE.y + 2 * PITCH, FACE.x - SPREAD, FACE.y + RING),
      dot: [FACE.x - SPREAD, FACE.y + RING],
    },
    select: {
      x: SELECT_X + 12,
      y: BOTTOM_ROW,
      side: 'bottom-left',
      line: `M${SELECT_X} ${ROW_Y + 7}V${BOTTOM_ROW - 16}`,
      dot: [SELECT_X, ROW_Y + 5],
    },
    start: {
      x: START_X - 12,
      y: BOTTOM_ROW,
      side: 'bottom-right',
      line: `M${START_X} ${ROW_Y + 7}V${BOTTOM_ROW - 16}`,
      dot: [START_X, ROW_Y + 5],
    },
  }
  const STICK_LABEL = { x: LEFT_COL, y: STICK.y, line: `M${lx} ${STICK.y}H${STICK.x - WELL}`, dot: [STICK.x - WELL, STICK.y] as Pt }

  const pct = (n: number, of: number) => `${(n / of) * 100}%`

  function stickLabel(): [string, string] {
    if (!profile) return ['', '']
    return [modeLabel(profile.stick), profile.selectStick ? `SELECT: ${modeLabel(profile.selectStick)}` : '']
  }
  function modeLabel(mode: StickMode): string {
    if (mode !== 'keys' || !profile) return stickModeLabel(mode)
    const [u, d, l, r] = profile.stickKeys.map((k) => keyLabel(k, keys))
    if (u === 'W' && d === 'S' && l === 'A' && r === 'D') return 'WASD'
    if (u === '↑' && d === '↓' && l === '←' && r === '→') return 'Arrows'
    return `${u} ${l} ${d} ${r}`
  }
  const stickHeld = $derived(!!profile && profile.stick === 'keys' && profile.stickKeys.some((k) => held.has(k)))
  const stickOn = $derived(stickHeld || Math.hypot(stick[0], stick[1]) > 0.3)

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
    const scale = VW / box.width
    const x = ((e.clientX - box.left) * scale - STICK.x) / 30
    const y = ((e.clientY - box.top) * scale - STICK.y) / 30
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

{#snippet hit(name: string, x: number, y: number, w = 48, h = 48)}
  {#if demo}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <g class="hit" onpointerdown={() => press(name, true)} onpointerup={() => press(name, false)} onpointerleave={() => on(name) && press(name, false)}>
      <rect x={x - w / 2} y={y - h / 2} width={w} height={h} fill="transparent" />
    </g>
  {/if}
{/snippet}

<div class="pad" class:demo style:aspect-ratio="{VW} / {VH}">
  <svg viewBox="0 0 {VW} {VH}" aria-label="The PSP's buttons">
    <defs>
      <linearGradient id="psp-body" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" class="body-0" />
        <stop offset="0.55" class="body-1" />
        <stop offset="1" class="body-2" />
      </linearGradient>
      <linearGradient id="psp-edge" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#fff" stop-opacity="0.2" />
        <stop offset="0.35" stop-color="#fff" stop-opacity="0.06" />
        <stop offset="0.7" stop-color="#fff" stop-opacity="0.025" />
        <stop offset="1" stop-color="#fff" stop-opacity="0.06" />
      </linearGradient>
      <linearGradient id="psp-key" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" class="key-0" />
        <stop offset="1" class="key-1" />
      </linearGradient>
      <linearGradient id="psp-hole" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#000" stop-opacity="0.5" />
        <stop offset="1" stop-color="#000" stop-opacity="0.2" />
      </linearGradient>
      <radialGradient id="psp-nub" cx="0.5" cy="0.35" r="0.7">
        <stop offset="0" class="key-0" />
        <stop offset="1" class="key-1" />
      </radialGradient>
      <clipPath id="psp-inside"><path d={BODY} /></clipPath>
      <filter id="psp-shadow" x="-20%" y="-100%" width="140%" height="300%"><feGaussianBlur stdDeviation="12" /></filter>
    </defs>

    <!-- the shadow under it -->
    <ellipse cx={BX + BW / 2} cy={BY + BH - 6} rx={BW / 2 - 40} ry="16" fill="#000" opacity="0.55" filter="url(#psp-shadow)" />

    <!-- L and R, behind the body's top corners -->
    <path class="shoulder" class:on={on('l')} d={shoulderPath(-1)} pathLength="100" />
    <path class="shoulder" class:on={on('r')} d={shoulderPath(1)} pathLength="100" />

    <!-- the body, its fine edge lit from above -->
    <path class="body" d={BODY} />
    <path d={BODY} fill="none" stroke="url(#psp-edge)" stroke-width="2.5" clip-path="url(#psp-inside)" />

    <!-- the screen's frame -->
    <rect class="bezel" x={SX - 9} y={SY - 9} width={SW + 18} height={SH + 18} rx="10" />

    <!-- the D-pad: four keys in a cross-shaped hollow -->
    <g class="hole">
      <rect x={PAD.x - ARM - DPAD_HOLE} y={PAD.y - HALF - DPAD_HOLE} width={2 * (ARM + DPAD_HOLE)} height={2 * (HALF + DPAD_HOLE)} rx="7" />
      <rect x={PAD.x - HALF - DPAD_HOLE} y={PAD.y - ARM - DPAD_HOLE} width={2 * (HALF + DPAD_HOLE)} height={2 * (ARM + DPAD_HOLE)} rx="7" />
    </g>
    {#each ['up', 'right', 'down', 'left'] as dir (dir)}
      <path class="key" class:on={on(dir)} d={dpadKey(dir)} />
      <path class="arrow" class:on={on(dir)} d={dpadArrow(dir)} />
    {/each}

    <!-- the stick -->
    <circle class="well" cx={STICK.x} cy={STICK.y} r={WELL} />
    <g transform="translate({STICK.x + stick[0] * (WELL - NUB - 1.5)} {STICK.y + stick[1] * (WELL - NUB - 1.5)})">
      <circle
        class="nub"
        class:on={stickOn}
        r={NUB}
        onpointerdown={stickDown}
        onpointermove={stickMove}
        onpointerup={stickUp}
        role="presentation"
      />
      <circle class="nub-ring" r={NUB - 5} />
    </g>

    <!-- the face buttons -->
    {#each Object.entries(FACE_AT) as [name, [x, y]] (name)}
      <circle class="well" cx={x} cy={y} r={RING + 2.5} />
      <circle class="key" class:on={on(name)} cx={x} cy={y} r={RING} />
      <g class="symbol" class:on={on(name)} transform="translate({x} {y})">
        {#if name === 'triangle'}
          <path d="M0 -6.4L5.8 3.6H-5.8Z" />
        {:else if name === 'circle'}
          <circle r="5.8" />
        {:else if name === 'cross'}
          <path d="M-5 -5L5 5M5 -5L-5 5" />
        {:else}
          <rect x="-5" y="-5" width="10" height="10" />
        {/if}
      </g>
    {/each}

    <!-- the row of small keys under the screen: HOME, the volume, SELECT and START -->
    <text class="legend" x={HOME_X} y={ROW_Y - 10}>HOME</text>
    <rect class="small dim" x={HOME_X - 15} y={ROW_Y - 4.5} width="30" height="9" rx="4.5" />
    <text class="legend" x={VOL_X} y={ROW_Y - 10}>VOL</text>
    <rect class="small dim" x={VOL_X - 24} y={ROW_Y - 4} width="21" height="8" rx="4" />
    <rect class="small dim" x={VOL_X + 3} y={ROW_Y - 4} width="21" height="8" rx="4" />
    <path class="vol-sign" d="M{VOL_X - 17} {ROW_Y}h7M{VOL_X + 10} {ROW_Y}h7M{VOL_X + 13.5} {ROW_Y - 3.5}v7" />
    <text class="legend" x={SELECT_X} y={ROW_Y - 10}>SELECT</text>
    <rect class="small key" class:on={on('select')} x={SELECT_X - 15} y={ROW_Y - 4.5} width="30" height="9" rx="4.5" />
    <text class="legend" x={START_X} y={ROW_Y - 10}>START</text>
    <rect class="small key" class:on={on('start')} x={START_X - 15} y={ROW_Y - 4.5} width="30" height="9" rx="4.5" />

    <!-- the lines from the labels to their buttons -->
    {#if profile}
      {#each Object.entries(LABELS) as [name, label] (name)}
        {@const key = profile.buttons[name] ?? ''}
        <g class="leader" class:none={!key} class:on={on(name) || (!!key && held.has(key))}>
          <path d={label.line} />
          <circle cx={label.dot[0]} cy={label.dot[1]} r="2.25" />
        </g>
      {/each}
      <g class="leader" class:on={stickOn}>
        <path d={STICK_LABEL.line} />
        <circle cx={STICK_LABEL.dot[0]} cy={STICK_LABEL.dot[1]} r="2.25" />
      </g>
    {/if}

    <!-- where the mouse presses them, in the demo -->
    {@render hit('l', BX + 75, BY + 12, 170, 56)}
    {@render hit('r', BX + BW - 75, BY + 12, 170, 56)}
    {@render hit('up', PAD.x, PAD.y - 28, 36, 40)}
    {@render hit('down', PAD.x, PAD.y + 28, 36, 40)}
    {@render hit('left', PAD.x - 28, PAD.y, 40, 36)}
    {@render hit('right', PAD.x + 28, PAD.y, 40, 36)}
    {#each Object.entries(FACE_AT) as [name, [x, y]] (name)}
      {@render hit(name, x, y, 34, 34)}
    {/each}
    {@render hit('select', SELECT_X, ROW_Y, 46, 30)}
    {@render hit('start', START_X, ROW_Y, 46, 30)}
  </svg>

  <div class="screen-slot" style:left={pct(SX, VW)} style:top={pct(SY, VH)} style:width={pct(SW, VW)}><Screen /></div>

  {#if profile}
    {#each Object.entries(LABELS) as [name, label] (name)}
      {@const key = profile.buttons[name] ?? ''}
      <span class="label {label.side}" style:left={pct(label.x, VW)} style:top={pct(label.y, VH)}>
        <span class="chip" class:none={!key} class:lit={key && held.has(key)}>{keyLabel(key, keys)}</span>
      </span>
    {/each}
    {@const [main, withSelect] = stickLabel()}
    <span class="label left" style:left={pct(STICK_LABEL.x, VW)} style:top={pct(STICK_LABEL.y, VH)}>
      <span class="chip" class:lit={stickHeld}>{main}</span>
      {#if withSelect}<span class="also">{withSelect}</span>{/if}
    </span>
  {/if}

  {#if menu}<span class="menu-note" style:top={pct(TOP_ROW, VH)}>The PSP's menu is open: its buttons are not sent.</span>{/if}
</div>

<style>
  .pad {
    position: relative;
    width: 1040px;
    max-width: 100%;
    margin: 0 auto;
    container-type: inline-size;
  }
  svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
  }

  /* The body: dark, lit softly from above. */
  .body-0 {
    stop-color: color-mix(in oklab, var(--ink-4), white 6%);
  }
  .body-1 {
    stop-color: var(--ink-3);
  }
  .body-2 {
    stop-color: var(--ink-2);
  }
  .body {
    fill: url(#psp-body);
    stroke: rgb(0 0 0 / 0.6);
    stroke-width: 1.5;
  }
  .bezel {
    fill: var(--ink-0);
    stroke: rgb(255 255 255 / 0.05);
  }

  /* Keys and buttons: a little lighter than the body, in hollows a little darker. */
  .key-0 {
    stop-color: color-mix(in oklab, var(--ink-4), white 9%);
  }
  .key-1 {
    stop-color: var(--ink-4);
  }
  .hole rect,
  .well {
    fill: url(#psp-hole);
  }
  .key,
  .nub {
    fill: url(#psp-key);
    stroke: rgb(255 255 255 / 0.09);
    stroke-width: 1;
    transition:
      fill 0.06s,
      filter 0.06s;
  }
  .nub {
    fill: url(#psp-nub);
  }
  .nub-ring {
    fill: none;
    stroke: rgb(0 0 0 / 0.25);
    stroke-width: 1;
    pointer-events: none;
  }
  .key.on,
  .shoulder.on {
    filter: drop-shadow(0 0 7px color-mix(in oklab, var(--accent), transparent 35%));
  }
  .key.on {
    fill: var(--accent);
    stroke: none;
  }
  .nub.on {
    fill: var(--accent);
    stroke: none;
    filter: drop-shadow(0 0 7px color-mix(in oklab, var(--accent), transparent 35%));
  }
  .nub.on + .nub-ring {
    stroke: rgb(0 0 0 / 0.18);
  }
  .shoulder {
    fill: none;
    stroke: color-mix(in oklab, var(--ink-4), white 7%);
    stroke-width: 20;
    stroke-linecap: round;
    stroke-dasharray: 48 100;
    transition: stroke 0.06s;
  }
  .shoulder.on {
    stroke: var(--accent);
  }
  .arrow {
    fill: var(--text-3);
    pointer-events: none;
  }
  .arrow.on {
    fill: var(--ink-0);
  }
  .symbol {
    fill: none;
    stroke: var(--text-2);
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
    pointer-events: none;
  }
  .symbol.on {
    stroke: var(--ink-0);
  }
  .small {
    stroke-width: 1;
  }
  .dim {
    fill: var(--ink-4);
    stroke: rgb(255 255 255 / 0.07);
  }
  .vol-sign {
    stroke: var(--text-3);
    stroke-width: 1.2;
    opacity: 0.8;
  }
  .legend {
    fill: var(--text-3);
    font-size: 8px;
    font-weight: 650;
    letter-spacing: 0.12em;
    text-anchor: middle;
  }

  /* The lines from the labels: thin, lit with their button. */
  .leader {
    pointer-events: none;
  }
  .leader path {
    fill: none;
    stroke: rgb(255 255 255 / 0.2);
    stroke-width: 1;
    vector-effect: non-scaling-stroke;
  }
  .leader circle {
    fill: var(--text-3);
  }
  .leader.none path {
    stroke: rgb(255 255 255 / 0.1);
    stroke-dasharray: 2 3;
  }
  .leader.none circle {
    fill: var(--ink-4);
  }
  .leader.on path {
    stroke: var(--accent);
  }
  .leader.on circle {
    fill: var(--accent);
  }

  .demo .hit,
  .demo .nub {
    cursor: pointer;
  }
  /* The screen, in the drawing's frame. */
  .screen-slot {
    position: absolute;
    aspect-ratio: 480 / 272;
  }

  /* The labels: keys, in columns beside the PSP. Their size goes with the drawing's. */
  .label {
    position: absolute;
    display: flex;
    font-size: max(10px, 1.155cqw);
    pointer-events: none;
  }
  .label.left {
    translate: -100% -50%;
    max-width: 16%;
    justify-content: flex-end;
  }
  .label.right {
    translate: 0 -50%;
    max-width: 16%;
  }
  .label.top {
    translate: -50% -50%;
    max-width: 20%;
  }
  .label.bottom-left {
    translate: -100% -50%;
    max-width: 20%;
  }
  .label.bottom-right {
    translate: 0 -50%;
    max-width: 20%;
  }
  .chip {
    min-width: 2.1em;
    overflow: hidden;
    padding: 0.12em 0.6em;
    border: 1px solid var(--line-2);
    border-bottom-width: 2px;
    border-radius: 0.5em;
    background: var(--ink-3);
    color: var(--text);
    font-weight: 600;
    line-height: 1.45;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
    transition:
      background 0.06s,
      color 0.06s;
  }
  .chip.none {
    border-style: dashed;
    border-bottom-width: 1px;
    background: none;
    color: var(--text-3);
    font-weight: 500;
  }
  .chip.lit {
    border-color: transparent;
    background: var(--accent);
    color: var(--ink-0);
  }
  .also {
    position: absolute;
    top: calc(100% + 0.3em);
    right: 0;
    color: var(--text-3);
    font-size: 0.92em;
    white-space: nowrap;
  }
  .menu-note {
    position: absolute;
    left: 50%;
    translate: -50% -50%;
    color: var(--warn);
    font-size: 12.5px;
  }
</style>

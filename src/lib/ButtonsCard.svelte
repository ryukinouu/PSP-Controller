<script lang="ts">
  // The profile's buttons: what each PSP button presses (a key, the mouse, the virtual Xbox
  // controller), SELECT combinations, the stick and timing.
  import { BUTTON_LABELS, STICK_MODES, stickMoves } from './format.ts'
  import Icon from './Icon.svelte'
  import KeySlot from './KeySlot.svelte'
  import { app, currentProfile, editProfile } from './store.svelte.ts'
  import { BTN, type StickMode } from './types.ts'

  const profile = $derived(currentProfile())
  const pressed = $derived(app.status?.input.buttons ?? 0)
  const buttons = $derived(app.setup?.buttons ?? [])
  const comboChoices = $derived(buttons.filter((b) => b !== 'select' && !(profile && b in profile.combos)))
  const DIRS = ['Up', 'Down', 'Left', 'Right']
  const analog = $derived(!!profile && (['mouse', 'padLeft', 'padRight'] as StickMode[]).some((m) => stickMoves(profile, m)))
</script>

{#if profile}
  <section class="surface card">
    <h3 class="section-title">Buttons</h3>
    <div class="grid">
      {#each buttons as name (name)}
        <div class="row" class:on={pressed & BTN[name]}>
          <span class="name">{BUTTON_LABELS[name] ?? name}</span>
          <KeySlot
            label={BUTTON_LABELS[name] ?? name}
            value={profile.buttons[name] ?? ''}
            onchange={(code) => editProfile((p) => (p.buttons[name] = code))}
          />
        </div>
      {/each}
    </div>

    <h3 class="section-title">SELECT held with</h3>
    <p class="hint">
      SELECT is a button of its own when tapped, and its key is held while SELECT is held alone. Held with another button, it presses the key
      given here instead of that button's.
    </p>
    <div class="grid">
      {#each Object.entries(profile.combos) as [name, code] (name)}
        <div class="row" class:on={pressed & BTN.select && pressed & BTN[name]}>
          <span class="name">SELECT + {BUTTON_LABELS[name] ?? name}</span>
          <KeySlot label="SELECT + {BUTTON_LABELS[name] ?? name}" value={code} onchange={(c) => editProfile((p) => (p.combos[name] = c))} />
          <button class="btn btn-quiet btn-icon btn-s" aria-label="Remove" onclick={() => editProfile((p) => delete p.combos[name])}
            ><Icon name="x" size={14} /></button
          >
        </div>
      {/each}
      {#if comboChoices.length > 0}
        <div class="row">
          <select
            class="choice"
            aria-label="Add a SELECT combination"
            onchange={(e) => {
              const name = e.currentTarget.value
              e.currentTarget.value = ''
              if (name) editProfile((p) => (p.combos[name] = ''))
            }}
          >
            <option value="">Add SELECT + …</option>
            {#each comboChoices as name (name)}
              <option value={name}>SELECT + {BUTTON_LABELS[name] ?? name}</option>
            {/each}
          </select>
        </div>
      {/if}
    </div>

    <h3 class="section-title">Stick</h3>
    <div class="segments" role="radiogroup" aria-label="The stick">
      {#each STICK_MODES as [mode, label] (mode)}
        <button
          role="radio"
          aria-checked={profile.stick === mode}
          class:active={profile.stick === mode}
          onclick={() =>
            editProfile((p) => {
              p.stick = mode
              if (p.selectStick === mode) p.selectStick = null
            })}>{label}</button
        >
      {/each}
    </div>
    <label class="slider">
      <span>With SELECT held</span>
      <select
        class="choice"
        aria-label="What the stick does with SELECT held"
        value={profile.selectStick ?? 'same'}
        onchange={(e) => {
          const v = e.currentTarget.value
          editProfile((p) => (p.selectStick = v === 'same' ? null : (v as StickMode)))
        }}
      >
        <option value="same">The same</option>
        {#each STICK_MODES.filter(([m]) => m !== profile.stick) as [mode, label] (mode)}
          <option value={mode}>{label}</option>
        {/each}
      </select>
    </label>
    {#if profile.selectStick}
      <p class="hint">With SELECT held the stick is {STICK_MODES.find(([m]) => m === profile.selectStick)?.[1].toLowerCase()}; SELECT then counts only when tapped.</p>
    {/if}
    {#if stickMoves(profile, 'keys')}
      <div class="grid">
        {#each DIRS as dir, i (dir)}
          <div class="row">
            <span class="name">{dir}</span>
            <KeySlot label="Stick {dir}" value={profile.stickKeys[i]} onchange={(c) => editProfile((p) => (p.stickKeys[i] = c))} />
          </div>
        {/each}
      </div>
    {/if}
    {#if stickMoves(profile, 'keys')}
      <label class="slider">
        <span>{analog ? 'Dead zone (keys)' : 'Dead zone'}</span>
        <input
          type="range"
          min="10"
          max="90"
          step="5"
          value={profile.deadZone}
          onchange={(e) => editProfile((p) => (p.deadZone = Number(e.currentTarget.value)))}
        />
        <span class="value">{profile.deadZone}%</span>
      </label>
    {/if}
    {#if analog}
      <label class="slider">
        <span>Dead zone</span>
        <input
          type="range"
          min="0"
          max="40"
          step="1"
          value={profile.analogDeadZone}
          onchange={(e) => editProfile((p) => (p.analogDeadZone = Number(e.currentTarget.value)))}
        />
        <span class="value">{profile.analogDeadZone}%</span>
      </label>
    {/if}
    {#if stickMoves(profile, 'mouse')}
      <label class="slider">
        <span>Pointer speed</span>
        <input
          type="range"
          min="200"
          max="3000"
          step="100"
          value={profile.mouseSpeed}
          onchange={(e) => editProfile((p) => (p.mouseSpeed = Number(e.currentTarget.value)))}
        />
        <span class="value">{profile.mouseSpeed} px/s</span>
      </label>
      <label class="slider">
        <span>Acceleration</span>
        <input
          type="range"
          min="0"
          max="100"
          step="5"
          value={profile.mouseAccel}
          onchange={(e) => editProfile((p) => (p.mouseAccel = Number(e.currentTarget.value)))}
        />
        <span class="value">{profile.mouseAccel}%</span>
      </label>
      <p class="hint">A small push moves the pointer slowly, a full push at its speed; more acceleration makes small pushes finer.</p>
    {/if}

    <h3 class="section-title">Timing</h3>
    <label class="slider">
      <span>Shortest press</span>
      <input
        type="range"
        min="0"
        max="100"
        step="2"
        value={profile.minHoldMs}
        onchange={(e) => editProfile((p) => (p.minHoldMs = Number(e.currentTarget.value)))}
      />
      <span class="value">{profile.minHoldMs} ms</span>
    </label>
    <label class="slider">
      <span>SELECT held</span>
      <input
        type="range"
        min="150"
        max="1000"
        step="50"
        value={profile.selectHoldMs}
        onchange={(e) => editProfile((p) => (p.selectHoldMs = Number(e.currentTarget.value)))}
      />
      <span class="value">{profile.selectHoldMs} ms</span>
    </label>
  </section>
{/if}

<style>
  .card {
    padding: 4px 18px 18px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 2px 18px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 38px;
    padding: 0 8px;
    border-radius: 8px;
    transition: background 0.06s;
  }
  .row.on {
    background: color-mix(in oklab, var(--accent), transparent 86%);
  }
  .name {
    flex: none;
    width: 92px;
    color: var(--text-2);
    font-size: 13px;
  }
  .hint {
    margin: -2px 0 8px;
    color: var(--text-3);
    font-size: 12.5px;
  }
  .segments {
    display: inline-flex;
    margin-bottom: 8px;
    padding: 3px;
    border: 1px solid var(--line-2);
    border-radius: 10px;
  }
  .segments button {
    height: 28px;
    padding: 0 14px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: var(--text-2);
    font-weight: 600;
    cursor: pointer;
  }
  .segments button.active {
    background: var(--ink-4);
    color: var(--text);
  }
  .slider {
    display: grid;
    grid-template-columns: 110px minmax(0, 1fr) 70px;
    align-items: center;
    gap: 12px;
    max-width: 480px;
    min-height: 34px;
    padding: 0 8px;
    color: var(--text-2);
    font-size: 13px;
  }
  .slider input {
    accent-color: var(--accent);
  }
  .value {
    color: var(--text);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
</style>

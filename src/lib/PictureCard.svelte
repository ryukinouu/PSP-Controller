<script lang="ts">
  // Where the picture comes from: any window (a game's window also picks the profile last used
  // with its program), the whole screen, or the test picture; whether the picture and the
  // sound go to the PSP, and how the picture is made to fit.
  import { openProPage } from './api.ts'
  import { choiceLabel, downscalingNote, gameLabel, screenLabel, soundLine, windowLabel } from './format.ts'
  import Icon from './Icon.svelte'
  import { app, choose, currentProfile, editProfile, refreshWindows, setKeysOnlyToGame } from './store.svelte.ts'
  import type { Choice, Filter } from './types.ts'

  const profile = $derived(currentProfile())
  const choice = $derived(app.setup?.choice ?? null)
  const s = $derived(app.status)
  // Downscaling (Raven Suite Pro): what it does in the Pro version, or why the picture uses
  // Sharp (area) meanwhile; in the base version, that it comes with Raven Suite Pro.
  const note = $derived(profile ? downscalingNote(profile.filter, s?.pro) : null)
  const demo = $derived(!!app.setup?.demo)
  const system = $derived(app.setup?.system ?? 'windows')
  // A Wayland session: the list has only the windows of X11 programs, and "the whole screen"
  // is whatever the person picks in the desktop's own dialog.
  const wayland = $derived(!!app.setup?.wayland)
  const picked = $derived(wayland && choice?.kind === 'screen')
  const same = (a: string, b: string | undefined) => a.toLowerCase() === (b ?? '').toLowerCase()

  const selected = $derived.by(() => {
    if (!choice) return 'none'
    if (choice.kind !== 'window') return choice.kind
    const mine = app.windows.filter((w) => same(w.program, choice.program) && (!choice.folder || same(w.folder, choice.folder)))
    const w = mine.find((w) => w.title === choice.title) ?? mine[0]
    return w ? `w${w.id}` : 'missing'
  })
  const game = $derived(
    choice?.kind === 'window'
      ? app.setup?.games.find((g) => same(g.program, choice.program) && (!g.folder || !choice.folder || same(g.folder, choice.folder)))
      : undefined,
  )

  function pick(value: string) {
    let next: Choice | null = null
    if (value === 'screen' || value === 'test') next = { kind: value }
    else if (value.startsWith('w')) {
      const w = app.windows.find((w) => `w${w.id}` === value)
      if (w) next = { kind: 'window', program: w.program, title: w.title, folder: w.folder }
    } else if (value === 'missing') return
    void choose(next)
  }
</script>

{#if profile}
  <section class="surface card">
    <h3 class="section-title">Picture</h3>
    <div class="line">
      <select class="choice wide" aria-label="The picture to send" value={selected} onchange={(e) => pick(e.currentTarget.value)} onfocus={refreshWindows}>
        <option value="none">Choose the game's window…</option>
        {#if selected === 'missing' && choice?.kind === 'window'}
          <option value="missing">{choice.title} (not open)</option>
        {/if}
        {#if !demo}
          <optgroup label={wayland ? 'Windows of X11 programs' : 'Windows'}>
            {#each app.windows as w (w.id)}
              <option value="w{w.id}">{windowLabel(w)}{w.minimized ? ' (minimized)' : ''}</option>
            {/each}
          </optgroup>
        {/if}
        <optgroup label="Other">
          {#if !demo}<option value="screen">{screenLabel(wayland)}</option>{/if}
          <option value="test">Test picture (times the delay)</option>
        </optgroup>
      </select>
      <button class="btn btn-ghost btn-icon btn-s" aria-label="Look for windows again" onclick={refreshWindows}><Icon name="refresh" size={14} /></button>
    </div>
    <p class="hint">
      {#if s?.targetNote}
        <span class="warn">{s.targetNote}</span>
      {:else if s?.target}
        {choiceLabel(choice, wayland)}: {s.pc.sourceWidth > 0 ? `${s.pc.sourceWidth} × ${s.pc.sourceHeight}` : `${s.target.width} × ${s.target.height}`}{s.inFront ? ', in front' : ''}.
      {:else if choice?.kind === 'test'}
        A picture of PSP-Controller's own. Hold × on the PSP: the square in the middle turns white, and the PSP times how long that took.
      {:else if picked}
        {s?.pictureOn && s.pc.sourceWidth > 0 ? `Picked in the desktop's dialog: ${s.pc.sourceWidth} × ${s.pc.sourceHeight}. ` : ''}When you start playing, the desktop
        asks which window or screen to show. PSP-Controller cannot see which window that is, tell whether it is in front or bring it forward: click
        the game yourself, and the keys go to whichever window is in front.
      {:else if choice?.kind === 'screen'}
        The main screen, all of it, for a game that cannot be captured as a window.
      {:else if wayland}
        This is a Wayland session, where an app can list only the windows of X11 programs, which most games are. For any other window, choose
        “{screenLabel(true)}”.
      {:else}
        Any window: the game's, an emulator's, a launcher's.
      {/if}
    </p>
    {#if game}
      <p class="hint">{gameLabel(game)} plays with {profile.name}: choosing its window again picks that profile.</p>
    {/if}
    {#if system === 'windows' && (!choice || choice.kind === 'window')}
      <p class="hint fullscreen">
        A game in exclusive full screen may give a black or frozen picture and minimizes when another window comes up: set it to windowed or
        borderless (full-screen window) in its options. If it has neither, choose the whole screen.
      </p>
    {/if}

    <div class="toggles">
      <div class="toggle">
        <span><strong>Picture on the PSP</strong><small>The game's window, on the PSP's screen</small></span>
        <button class="switch" role="switch" aria-checked={profile.picture} aria-label="Picture on the PSP" onclick={() => editProfile((p) => (p.picture = !p.picture))}
        ></button>
      </div>
      <div class="toggle">
        <span
          ><strong>Sound on the PSP</strong><small>{soundLine(s, system, choice?.kind === 'screen')}</small></span
        >
        <button class="switch" role="switch" aria-checked={profile.sound} aria-label="Sound on the PSP" onclick={() => editProfile((p) => (p.sound = !p.sound))}
        ></button>
      </div>
      <div class="toggle">
        <span><strong>Fill the PSP's screen</strong><small>16:9 games fill it with no bars; other shapes keep theirs</small></span>
        <button class="switch" role="switch" aria-checked={profile.fill} aria-label="Fill the PSP's screen" onclick={() => editProfile((p) => (p.fill = !p.fill))}
        ></button>
      </div>
      <div class="toggle">
        <span
          ><strong>Keys only to the game</strong><small
            >{picked
              ? 'Not for a picture picked in the desktop’s dialog: the keys go to the window in front'
              : 'PSP buttons press keys only while the game’s window is in front'}</small
          ></span
        >
        <button
          class="switch"
          role="switch"
          aria-checked={app.setup?.keysOnlyToGame}
          aria-label="Keys only to the game"
          onclick={() => setKeysOnlyToGame(!app.setup?.keysOnlyToGame)}
        ></button>
      </div>
    </div>

    <div class="line options">
      <label>
        <span>Scaling</span>
        <select class="choice" value={profile.filter} onchange={(e) => editProfile((p) => (p.filter = e.currentTarget.value as Filter))}>
          <option value="area">Sharp (area)</option>
          <option value="nearest">Blocky (nearest)</option>
          <option value="downscaling">Downscaling (Pro)</option>
        </select>
      </label>
      <label>
        <span>At most</span>
        <select class="choice" value={String(profile.maxFps)} onchange={(e) => editProfile((p) => (p.maxFps = Number(e.currentTarget.value)))}>
          <option value="60">60 pictures a second</option>
          <option value="30">30 pictures a second</option>
          <option value="20">20 pictures a second</option>
        </select>
      </label>
    </div>
    {#if note?.text}
      <div class="pro-note" class:locked={note.tone === 'warn'}>
        <span class="pill">Pro</span>
        <p>{note.text}</p>
        {#if note.about}
          <button class="btn btn-ghost btn-s" onclick={() => void openProPage()}>About Pro</button>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .card {
    padding: 4px 18px 18px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .wide {
    flex: 1;
    min-width: 0;
  }
  .hint {
    margin: 8px 2px 6px;
    color: var(--text-3);
    font-size: 12.5px;
  }
  .warn {
    color: var(--warn);
  }
  .toggles {
    display: grid;
    margin: 6px 0 10px;
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 9px 2px;
  }
  .toggle + .toggle {
    border-top: 1px solid var(--line);
  }
  .toggle > span {
    display: grid;
    flex: 1;
    min-width: 0;
  }
  .toggle strong {
    font-size: 13.5px;
    font-weight: 600;
  }
  .toggle small {
    color: var(--text-3);
    font-size: 12px;
  }
  .options {
    flex-wrap: wrap;
    gap: 16px;
  }
  .pro-note {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-top: 12px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    color: var(--text-2);
    font-size: 12.5px;
  }
  .pro-note p {
    flex: 1;
    margin: 0;
    line-height: 1.45;
  }
  .pro-note.locked p {
    color: var(--text-3);
  }
  .pro-note .pill {
    flex: none;
    height: 20px;
    padding: 0 8px;
    border-color: transparent;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--accent);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .pro-note .btn {
    flex: none;
  }
  .options label {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-2);
    font-size: 13px;
  }
</style>

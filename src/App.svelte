<script lang="ts">
  // The window: the connection and Start at the top, the profile (and the games played with
  // it), the PSP drawn with its keys, then the profile's buttons, the picture and sound, and how
  // they are doing.
  import { onMount } from 'svelte'
  import ButtonsCard from './lib/ButtonsCard.svelte'
  import { connectionHint, connectionLabel, connectionTone, gameLabel, padNote } from './lib/format.ts'
  import Icon from './lib/Icon.svelte'
  import PictureCard from './lib/PictureCard.svelte'
  import PspPad from './lib/PspPad.svelte'
  import StatsCard from './lib/StatsCard.svelte'
  import {
    allow,
    app,
    copyPspApp,
    currentProfile,
    forgetGame,
    newProfile,
    openVigemPage,
    installVigem,
    removeProfile,
    selectProfile,
    setPlaying,
    setupDriver,
    start,
  } from './lib/store.svelte.ts'

  onMount(start)

  const s = $derived(app.status)
  const profile = $derived(currentProfile())
  const connected = $derived(s?.connection === 'connected')
  const changed = $derived(!!profile && !!app.setup?.changed.includes(profile.id))
  const games = $derived(app.setup && profile ? app.setup.games.filter((g) => g.profile === profile.id) : [])
  const pad = $derived(s ? padNote(s, app.setup?.system) : { text: '', tone: 'info' })

  let naming = $state(false)
  let newName = $state('')
  function create() {
    const name = newName.trim()
    if (!name || !profile) return
    void newProfile(profile.id, name)
    naming = false
    newName = ''
  }
</script>

<div class="shell">
  <header>
    <div class="brand">
      <span class="tile"><Icon name="gamepad" size={20} stroke={1.8} /></span>
      <span class="title">PSP-Controller</span>
    </div>
    {#if s}
      <span class="pill tone-{connectionTone(s)}"><span class="dot"></span>{connectionLabel(s)}</span>
    {/if}
    <div class="spacer"></div>
    {#if s}
      <button class="btn btn-primary play" disabled={!connected && !s.playing} onclick={() => setPlaying(!s.playing)}>
        <Icon name={s.playing ? 'stop' : 'play'} size={15} />
        {s.playing ? 'Stop' : 'Start playing'}
      </button>
    {/if}
  </header>

  <main>
    {#if app.setup?.demo}
      <div class="banner info">
        <Icon name="info" size={16} />
        <span>Demo: a pretend PSP. Press its buttons with the mouse; the keys are only written down here, never pressed.</span>
      </div>
    {/if}
    {#if s}
      <!-- What the system has to allow first (Linux, macOS), each with the button that asks. -->
      {#each s.needs as need (need.id)}
        <div class="banner warn">
          <Icon name="shield" size={16} />
          <span>{need.text}</span>
          <button class="btn btn-primary btn-s" disabled={s.driverBusy} onclick={() => allow(need.id)}>
            {#if s.driverBusy}<Icon name="refresh" size={13} spin />{/if}{need.action}
          </button>
        </div>
      {/each}
    {/if}
    {#if s && connectionHint(s) && !connected}
      <div class="banner" class:danger={s.connection === 'refused'} class:warn={s.connection !== 'refused'}>
        <Icon name={s.connection === 'refused' ? 'shield' : 'cable'} size={16} />
        <span>{connectionHint(s)}</span>
        {#if s.connection === 'noDriver'}
          <button class="btn btn-primary btn-s" disabled={s.driverBusy} onclick={setupDriver}>
            {#if s.driverBusy}<Icon name="refresh" size={13} spin />{/if}Set up the driver
          </button>
        {/if}
        {#if s.canCopyPspApp}
          <button class="btn btn-primary btn-s" disabled={app.copying} onclick={copyPspApp}>
            {#if app.copying}<Icon name="refresh" size={13} spin />{/if}Copy to the PSP
          </button>
        {/if}
      </div>
    {/if}
    {#if s && connected && s.pspAppNote}
      <div class="banner info">
        <Icon name="info" size={16} />
        <span>{s.pspAppNote}</span>
      </div>
    {/if}
    {#if app.notice}
      <div class="banner" class:ok={app.noticeTone === 'ok'} class:danger={app.noticeTone === 'danger'}>
        <Icon name={app.noticeTone === 'ok' ? 'check' : 'warn'} size={16} />
        <span>{app.notice}</span>
      </div>
    {/if}

    {#if app.setup && profile}
      <div class="profile-bar">
        <label class="profile">
          <span class="section-title">Profile</span>
          <select class="choice" value={profile.id} onchange={(e) => selectProfile(e.currentTarget.value)}>
            {#each app.setup.profiles as p (p.id)}
              <option value={p.id}>{p.name}</option>
            {/each}
          </select>
        </label>
        {#if naming}
          <form
            class="naming"
            onsubmit={(e) => {
              e.preventDefault()
              create()
            }}
          >
            <!-- svelte-ignore a11y_autofocus -->
            <input class="name-field" placeholder="Name of the game" bind:value={newName} autofocus />
            <button class="btn btn-primary btn-s" type="submit" disabled={!newName.trim()}>Make it</button>
            <button class="btn btn-quiet btn-s" type="button" onclick={() => (naming = false)}>Cancel</button>
          </form>
        {:else}
          <button class="btn btn-ghost btn-s" onclick={() => (naming = true)}><Icon name="plus" size={14} />New profile</button>
          {#if profile.builtin && changed}
            <button class="btn btn-quiet btn-s" onclick={() => removeProfile(profile.id)}><Icon name="undo" size={14} />Put back as it came</button>
          {:else if !profile.builtin}
            <button class="btn btn-quiet btn-danger btn-s" onclick={() => removeProfile(profile.id)}><Icon name="trash" size={14} />Delete</button>
          {/if}
        {/if}
      </div>
    {/if}

    {#if games.length > 0}
      <div class="games">
        <span>Picked for</span>
        {#each games as g (g.key)}
          <span class="game" title={g.title}
            >{gameLabel(g)}<button class="forget" aria-label="Forget {gameLabel(g)}" onclick={() => forgetGame(g.key)}><Icon name="x" size={11} /></button></span
          >
        {/each}
      </div>
    {/if}
    {#if pad.text}
      <div class="banner pad" class:warn={pad.tone === 'warn'} class:info={pad.tone === 'info'}>
        <Icon name="gamepad" size={16} />
        <span>{pad.text}</span>
        {#if s?.pad === 'missing'}
          <div class="pad-actions">
            {#if app.vigemFailed && !s.vigemSetup}
              <button class="btn btn-ghost btn-s" onclick={openVigemPage}>Its page</button>
            {/if}
            <button class="btn btn-primary btn-s" disabled={!!s.vigemSetup} onclick={installVigem}>
              {#if s.vigemSetup}<Icon name="refresh" size={13} spin />{/if}
              {s.vigemSetup === 'downloading' ? 'Downloading…' : s.vigemSetup === 'installing' ? 'Installing…' : 'Install ViGEmBus'}
            </button>
          </div>
        {/if}
      </div>
    {/if}

    <PspPad />

    {#if profile?.notes}
      <p class="notes"><Icon name="info" size={15} /><span>{profile.notes}</span></p>
    {/if}

    <div class="columns">
      <ButtonsCard />
      <div class="side">
        <PictureCard />
        <StatsCard />
        {#if app.setup?.demo && s}
          <section class="surface log">
            <h3 class="section-title">Keys, written down</h3>
            {#if s.keyLog.length === 0}
              <p class="muted">Press a button on the drawing.</p>
            {:else}
              <p class="keys">{s.keyLog.join(' · ')}</p>
            {/if}
          </section>
        {/if}
      </div>
    </div>
    {#if app.setup}
      <p class="version">PSP-Controller {app.setup.version}</p>
    {/if}
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    height: 100vh;
    background: var(--ink-0);
  }
  header {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 18px 10px 14px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .tile {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: linear-gradient(150deg, color-mix(in oklab, var(--accent), white 12%), color-mix(in oklab, var(--accent), black 22%));
    color: var(--ink-0);
  }
  .title {
    font-family: var(--font-display);
    font-size: 16px;
    font-weight: 650;
  }
  .spacer {
    flex: 1;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
  }
  .tone-ok {
    color: var(--ok);
  }
  .tone-warn {
    color: var(--warn);
  }
  .tone-danger {
    color: var(--danger);
  }
  .tone-quiet .dot {
    animation: breathe 1.6s ease-in-out infinite;
  }
  @keyframes breathe {
    50% {
      opacity: 0.25;
    }
  }
  .play {
    min-width: 150px;
  }
  main {
    overflow-y: auto;
    padding: 16px 28px 30px;
    border-top: 1px solid var(--line);
    border-left: 1px solid var(--line);
    border-top-left-radius: 14px;
    background: var(--ink-1);
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: 1060px;
    margin: 0 auto 12px;
    padding: 10px 14px;
    border: 1px solid var(--line-2);
    border-radius: 12px;
    background: var(--ink-2);
    color: var(--text-2);
    font-size: 13.5px;
  }
  .banner > span {
    flex: 1;
  }
  .banner.info :global(svg) {
    color: var(--accent);
  }
  .banner.warn {
    border-color: color-mix(in oklab, var(--warn), transparent 65%);
  }
  .banner.warn :global(svg) {
    color: var(--warn);
  }
  .banner.danger {
    border-color: color-mix(in oklab, var(--danger), transparent 55%);
    color: var(--text);
  }
  .banner.danger > :global(svg) {
    color: var(--danger);
  }
  .banner.ok > :global(svg) {
    color: var(--ok);
  }
  .profile-bar {
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: 1060px;
    margin: 0 auto 6px;
  }
  .profile {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .profile .section-title {
    margin: 0;
  }
  .profile select {
    min-width: 230px;
    height: 32px;
    font-size: 14px;
    font-weight: 600;
  }
  .naming {
    display: flex;
    gap: 6px;
  }
  .name-field {
    width: 200px;
    height: 30px;
    padding: 0 10px;
    border: 1px solid var(--line-2);
    border-radius: 8px;
    outline: 0;
    background: var(--ink-3);
    color: var(--text);
  }
  .name-field:focus {
    border-color: var(--accent);
  }
  .games {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    max-width: 1060px;
    margin: 4px auto 10px;
    color: var(--text-3);
    font-size: 12.5px;
  }
  .game {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px 2px 10px;
    border: 1px solid var(--line-2);
    border-radius: 999px;
    color: var(--text-2);
  }
  .forget {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--text-3);
    cursor: pointer;
  }
  .forget:hover {
    background: var(--ink-4);
    color: var(--text);
  }
  .banner.pad {
    margin-top: 4px;
  }
  .pad-actions {
    display: flex;
    flex: none;
    gap: 8px;
  }
  .notes {
    display: flex;
    gap: 10px;
    max-width: 1060px;
    margin: 10px auto 18px;
    color: var(--text-3);
    font-size: 12.5px;
    line-height: 1.5;
  }
  .notes :global(svg) {
    margin-top: 2px;
    color: var(--accent);
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr);
    align-items: start;
    gap: 16px;
    max-width: 1060px;
    margin: 0 auto;
  }
  .side {
    display: grid;
    gap: 16px;
  }
  .log {
    padding: 4px 18px 14px;
  }
  .keys {
    color: var(--text-2);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }
  .version {
    margin-top: 20px;
    color: var(--text-3);
    font-size: 11.5px;
    text-align: center;
  }
</style>

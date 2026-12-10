<script lang="ts">
  // How the picture and the sound are doing, on the PC and on the PSP.
  import { fps, ms } from './format.ts'
  import { app } from './store.svelte.ts'

  const s = $derived(app.status)
  const psp = $derived(s?.pspStats ?? null)
  const pc = $derived(s?.pc)
  const tiles = $derived(pc ? pc.tiles.fill + pc.tiles.rle + pc.tiles.pal4 + pc.tiles.pal8 + pc.tiles.raw : 0)
</script>

{#if s}
  <section class="surface card">
    <h3 class="section-title">On the cable</h3>
    <dl>
      <dt>On the PSP</dt>
      <dd>{psp ? `${fps(psp.fpsX10 / 10)} pictures a second` : '-'}</dd>
      <dt>Button to PSP screen</dt>
      <dd>
        {#if psp && psp.latencySamples > 0}{ms(psp.latencyMs)}{:else}<span class="muted">Test picture, hold ×</span>{/if}
      </dd>
      <dt>From the game</dt>
      <dd>{pc && pc.captureFps > 0 ? `${fps(pc.captureFps)} a second, ${pc.sourceWidth} × ${pc.sourceHeight}` : '-'}</dd>
      <dt>Sent</dt>
      <dd>{pc && pc.sentFps > 0 ? `${fps(pc.sentFps)} a second, ${pc.frameKb.toFixed(1)} KB each, ${pc.mbPerS.toFixed(1)} MB/s` : '-'}</dd>
      <dt>Work per picture</dt>
      <dd>{pc && pc.sentFps > 0 ? `scale ${ms(pc.scaleMs)}, pack ${ms(pc.encodeMs)}${psp ? `, PSP ${ms(psp.decodeUs / 1000)}` : ''}` : '-'}</dd>
      {#if tiles > 0 && pc}
        <dt>Changed squares</dt>
        <dd>{tiles} of 510 a picture</dd>
      {/if}
      <dt>Sound</dt>
      <dd>
        {#if s.soundOn && psp}{ms(psp.audioMs)} waiting on the PSP{psp.audioUnderruns > 0 ? `, ${psp.audioUnderruns} gaps` : ''}{:else}-{/if}
      </dd>
      <dt>USB round trip</dt>
      <dd>{ms(s.pingMs)}</dd>
      {#if psp && psp.battery != null}
        <dt>PSP battery</dt>
        <dd>{psp.battery}%{psp.flags & 2 ? ', charging' : ''}</dd>
      {/if}
    </dl>
  </section>
{/if}

<style>
  .card {
    padding: 4px 18px 16px;
  }
  dl {
    display: grid;
    grid-template-columns: 150px minmax(0, 1fr);
    gap: 7px 12px;
    margin: 0;
    font-size: 13px;
  }
  dt {
    color: var(--text-3);
  }
  dd {
    margin: 0;
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
</style>

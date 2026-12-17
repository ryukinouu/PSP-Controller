<script lang="ts">
  // The PSP's screen in the window: the picture last sent to the PSP, 480 × 272, drawn pixel
  // for pixel; or, when no picture goes, what the PSP shows instead.
  import { preview } from './api.ts'
  import { pspToRgba } from './format.ts'
  import { app } from './store.svelte.ts'

  let canvas: HTMLCanvasElement | undefined = $state()
  let shownSeq = -1
  let busy = false

  const s = $derived(app.status)
  const showing = $derived(!!s && s.connection === 'connected' && s.playing && s.pictureOn && s.previewSeq > 0)

  $effect(() => {
    const seq = s?.previewSeq ?? 0
    if (!showing || !canvas || seq === shownSeq || busy) return
    busy = true
    const target = canvas
    preview()
      .then((bytes) => {
        const ctx = target.getContext('2d')
        if (!ctx || bytes.byteLength < 480 * 272 * 2) return
        const image = ctx.createImageData(480, 272)
        pspToRgba(bytes, image.data)
        ctx.putImageData(image, 0, 0)
        shownSeq = seq
      })
      .catch(() => {})
      .finally(() => (busy = false))
  })

  const words = $derived.by(() => {
    if (!s) return ['', '']
    if (s.connection === 'refused') return ['Paused', 'Another Raven Suite app has the USB connection.']
    if (s.connection !== 'connected') return ['No PSP', 'Start PSP-Controller on the PSP.']
    if (s.input.flags & 2) return ['PSP menu', 'SELECT + START closes it.']
    if (!s.playing) return ['Ready', 'Press Start playing.']
    if (s.pictureError) return ['No picture', s.pictureError]
    if (!s.pictureOn) return ['Controls only', 'The picture stays on the PC.']
    return ['Waiting for the picture', '']
  })
</script>

<div class="screen">
  <canvas bind:this={canvas} width="480" height="272" class:hidden={!showing}></canvas>
  {#if !showing}
    <div class="words">
      <strong>{words[0]}</strong>
      {#if words[1]}<span>{words[1]}</span>{/if}
    </div>
  {/if}
</div>

<style>
  /* Pixel for pixel when the window is wide enough (the drawing at 960 wide), smaller else. */
  .screen {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: 3px;
    background: #050609;
    box-shadow:
      inset 0 0 0 1px rgb(255 255 255 / 0.05),
      0 0 0 6px #050609;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    image-rendering: pixelated;
  }
  .hidden {
    visibility: hidden;
  }
  .words {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    gap: 6px;
    padding: 24px;
    text-align: center;
  }
  .words strong {
    color: var(--text-2);
    font-size: 16px;
    font-weight: 600;
  }
  .words span {
    max-width: 340px;
    color: var(--text-3);
    font-size: 13px;
  }
</style>

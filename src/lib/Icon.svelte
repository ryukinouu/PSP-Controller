<script lang="ts" module>
  // 24×24 line icons in Raven Suite's hand. `gamepad` is also this app's glyph on its tile
  // (tools/make_icon.py).
  export const PATHS: Record<string, string[]> = {
    gamepad: [
      'M7.8 5.2h8.4c2.7 0 4.6 1.8 5 4.4l1 5.8c.6 3.5-3.3 4.9-5 2.3l-.7-1c-.4-.7-1-1-1.8-1H9.3c-.8 0-1.4.3-1.8 1l-.7 1c-1.7 2.6-5.6 1.2-5-2.3l1-5.8c.4-2.6 2.3-4.4 5-4.4z',
      'M7.8 8.1v4.8',
      'M5.4 10.5h4.8',
      'M13.3 12.2a1 1 0 1 0 2 0a1 1 0 1 0-2 0',
      'M14.3 12.2h.01',
      'M16.7 9a1 1 0 1 0 2 0a1 1 0 1 0-2 0',
      'M17.7 9h.01',
    ],
    refresh: ['M20 12a8 8 0 1 1-2.34-5.66', 'M20 4v5h-5'],
    play: ['M8 5.5v13l11-6.5z'],
    stop: ['M7 7h10v10H7z'],
    check: ['M5 12.5l4.5 4.5L19 7.5'],
    info: ['M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18', 'M12 11v5', 'M12 7.6h.01'],
    warn: ['M12 4l9 15.5H3z', 'M12 10v4', 'M12 17h.01'],
    cable: ['M9 3v5', 'M15 3v5', 'M6 8h12v4a6 6 0 0 1-12 0z', 'M12 18v3'],
    plus: ['M12 5v14', 'M5 12h14'],
    trash: ['M4 7h16', 'M10 7V4h4v3', 'M6 7l1 13h10l1-13'],
    undo: ['M9 14L4 9l5-5', 'M4 9h10.5a5.5 5.5 0 0 1 0 11H11'],
    x: ['M6 6l12 12', 'M18 6L6 18'],
    window: ['M4.5 5h15A1.5 1.5 0 0 1 21 6.5v11a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5v-11A1.5 1.5 0 0 1 4.5 5z', 'M3 9h18'],
    sound: ['M4 9.5h3.5L12 6v12l-4.5-3.5H4z', 'M15.5 9a4 4 0 0 1 0 6', 'M18 6.5a7.5 7.5 0 0 1 0 11'],
    shield: ['M12 3l7.5 3v5.5c0 4.5-3.2 8-7.5 9.5-4.3-1.5-7.5-5-7.5-9.5V6z', 'M9 12l2.2 2.2L15.5 10'],
    keyboard: ['M4 6.5h16a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1z', 'M7 10h.01', 'M10.5 10h.01', 'M14 10h.01', 'M17 10h.01', 'M8 14h8'],
  }
</script>

<script lang="ts">
  let {
    name,
    size = 16,
    spin = false,
    stroke = 2,
  }: { name: string; size?: number; spin?: boolean; stroke?: number } = $props()
</script>

<svg
  class:spin
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#each PATHS[name] ?? [] as d (d)}
    <path {d} />
  {/each}
</svg>

<style>
  svg {
    flex: none;
  }
  .spin {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>

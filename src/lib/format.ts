// Words and numbers for the window, kept apart from the components so they can be tested.

import type { Choice, Filter, KeyName, ProStatus, Profile, Status, StickMode, System, WindowInfo } from './types.ts'

/** The PSP model from sceKernelGetModel(). */
export function modelName(model: number): string {
  switch (model) {
    case 0:
      return 'PSP-1000'
    case 1:
      return 'PSP-2000'
    case 2:
    case 3:
    case 5:
    case 6:
    case 8:
      return 'PSP-3000'
    case 4:
      return 'PSP Go'
    case 10:
      return 'PSP Street'
    default:
      return 'PSP'
  }
}

/** The connection, in a few words, for the pill at the top. */
export function connectionLabel(s: Status): string {
  switch (s.connection) {
    case 'connected':
      return s.psp ? `${modelName(s.psp.model)} connected` : 'PSP connected'
    case 'connecting':
      return 'Connecting'
    case 'noDriver':
      return 'PSP needs its driver'
    case 'noAccess':
      return 'PSP not allowed yet'
    case 'otherMode':
      return 'PSP in another mode'
    case 'refused':
      return 'Paused for another app'
    default:
      return 'Looking for the PSP'
  }
}

/** The tone of the pill: ok, warn, danger or quiet. */
export function connectionTone(s: Status): 'ok' | 'warn' | 'danger' | 'quiet' {
  switch (s.connection) {
    case 'connected':
      return 'ok'
    case 'noDriver':
    case 'noAccess':
    case 'otherMode':
    case 'connecting':
      return 'warn'
    case 'refused':
      return 'danger'
    default:
      return 'quiet'
  }
}

/** What to do now, under the pill. Nothing for a PSP that is not allowed yet: the notice with
 *  the button that allows it says it. */
export function connectionHint(s: Status): string {
  if (s.message) return s.message
  switch (s.connection) {
    case 'searching':
      return 'Start PSP-Controller on the PSP and connect it to this computer with a USB cable.'
    case 'noDriver':
      return 'Windows has not given the PSP its driver yet. Set it up once, and PSP-Controller finds the PSP from then on.'
    case 'connecting':
      return 'The PSP answered; saying hello.'
    default:
      return ''
  }
}

/** A key's name for people: "Space", "W", "Left Shift"; "Nothing" for none. */
export function keyLabel(code: string, keys: KeyName[]): string {
  if (!code) return 'Nothing'
  return keys.find((k) => k.code === code)?.label ?? code
}

/** The key code a key press names, if the app can press that key: KeyboardEvent.code is what
 *  the core uses too (keys.rs). */
export function keyFromEvent(e: { code: string }, keys: KeyName[]): string | null {
  return keys.some((k) => k.code === e.code) ? e.code : null
}

/** The PSP's buttons as the window names them. */
export const BUTTON_LABELS: Record<string, string> = {
  up: 'Up',
  down: 'Down',
  left: 'Left',
  right: 'Right',
  cross: 'Cross',
  circle: 'Circle',
  square: 'Square',
  triangle: 'Triangle',
  l: 'L',
  r: 'R',
  start: 'START',
  select: 'SELECT',
}

/** "The whole screen" in the picker: in a Wayland session the desktop asks what to show. */
export function screenLabel(wayland: boolean): string {
  return wayland ? 'A window or screen, picked in the desktop’s dialog' : 'The whole screen'
}

/** Where the picture comes from, in words. */
export function choiceLabel(choice: Choice | null, wayland = false): string {
  if (!choice) return 'No picture chosen'
  switch (choice.kind) {
    case 'screen':
      return wayland ? 'Picked in the desktop’s dialog' : 'The whole screen'
    case 'test':
      return 'Test picture'
    case 'window':
      return choice.title
  }
}

/** A window in the picker: its title, and its program when that adds something. */
export function windowLabel(w: WindowInfo): string {
  const program = w.program.replace(/\.exe$/i, '')
  const title = w.title.length > 70 ? `${w.title.slice(0, 67)}...` : w.title
  return title.toLowerCase().includes(program.toLowerCase()) ? title : `${title} (${program})`
}

/** A game's program for people: its file name, or its folder's name too when the file's name
 *  says little (every RPG Maker game's is Game.exe): "Lantern Keep (Game.exe)". */
export function gameLabel(g: { program: string; folder: string }): string {
  const name = g.program.replace(/\.exe$/i, '').toLowerCase()
  const folder = g.folder.toLowerCase()
  return g.folder && !folder.includes(name) && !name.includes(folder) ? `${g.folder} (${g.program})` : g.program
}

/** What the stick can do, as the window names it. */
export const STICK_MODES: [StickMode, string][] = [
  ['keys', 'Keys'],
  ['mouse', 'Mouse'],
  ['padLeft', 'Left stick'],
  ['padRight', 'Right stick'],
  ['off', 'Off'],
]

export function stickModeLabel(mode: StickMode): string {
  return STICK_MODES.find((m) => m[0] === mode)?.[1] ?? mode
}

/** Whether the profile moves the mouse with the stick (with SELECT held or not). */
export function stickMoves(p: Profile, mode: StickMode): boolean {
  return p.stick === mode || p.selectStick === mode
}

/** The line under "Sound on the PSP": what went wrong, what is sent, or what would be. */
export function soundLine(s: Pick<Status, 'soundError' | 'soundNote' | 'soundOn'> | null | undefined, system: System, screen: boolean): string {
  if (s?.soundError) return s.soundError
  if (s?.soundOn && s.soundNote) return s.soundNote
  if (s?.soundOn) return 'The game’s sound, and only the game’s, plays on the PSP'
  if (system === 'windows') return 'Only the game’s own sound is sent'
  if (screen) return 'Everything this computer plays is sent'
  return system === 'linux' ? 'The game’s own sound is sent; if it cannot be told apart, everything this computer plays' : 'Only the game’s own sound is sent'
}

/** The virtual controller, in a sentence; its tone. Empty when the profile does not use it. */
export function padNote(s: Status, system: System = 'windows'): { text: string; tone: 'info' | 'warn' } {
  switch (s.pad) {
    case 'missing':
      return {
        text:
          'This profile plays a virtual Xbox controller, for games that read only a gamepad. It needs the ViGEmBus driver, which is not on this PC. ' +
          'Install ViGEmBus downloads ViGEmBus 1.22.0 from its maker and installs it once you say yes to Windows (it is no longer worked on, but works on Windows 10 and 11).',
        tone: 'warn',
      }
    case 'unsupported':
    case 'error':
      return { text: s.padMessage, tone: 'warn' }
    case 'checking':
      return { text: system === 'windows' ? 'Looking for the ViGEmBus driver…' : 'Looking whether a virtual controller can be made…', tone: 'info' }
    case 'ready':
      return {
        text: `${system === 'windows' ? 'ViGEmBus is on this PC: a' : 'A'} virtual Xbox controller is plugged in while you play with this profile.`,
        tone: 'info',
      }
    case 'on':
      return { text: 'A virtual Xbox controller is plugged in: the game sees it like a real one.', tone: 'info' }
    case 'demo':
      return { text: 'Demo: the controller’s moves are written down; no controller is plugged in.', tone: 'info' }
    default:
      return { text: '', tone: 'info' }
  }
}

/** The line under Scaling while the profile asks for Downscaling: what it does, or, without Raven
 *  Suite Pro, that it is Pro and what the picture uses instead. `about`: show the button that
 *  opens Pro's page on the website. */
export function downscalingNote(filter: Filter, pro: ProStatus | undefined): { text: string; tone: 'info' | 'warn'; about: boolean } {
  if (filter !== 'downscaling') return { text: '', tone: 'info', about: false }
  // The base version: Downscaling is in the Pro version, which Raven Suite puts in its place.
  if (!pro?.build) {
    return {
      text: 'Downscaling comes with Raven Suite Pro. Raven Suite installs the Pro version of PSP-Controller once Pro is on. Until then the picture is made smaller with Sharp (area).',
      tone: 'warn',
      about: true,
    }
  }
  if (pro.downscaling) {
    return {
      text: 'Downscaling: after the picture is made smaller, its lettering and outlines are sharpened, so the small text of a 1080p or 720p game stays readable on the PSP. Thank you for supporting the project.',
      tone: 'info',
      about: false,
    }
  }
  const instead = ' Until then the picture is made smaller with Sharp (area).'
  const lead = 'Downscaling is part of Raven Suite Pro, the thank-you for people who support the project.'
  switch (pro.standing) {
    case 'expired':
      return {
        text: `${lead} Pro is paused: Raven Suite has not been able to check this PC's licence key for 30 days. Open Raven Suite once while the PC is online.${instead}`,
        tone: 'warn',
        about: false,
      }
    case 'unconfirmed':
      return { text: `${lead} Raven Suite's Pro on this PC could not be confirmed: open Raven Suite and look at its Pro page.${instead}`, tone: 'warn', about: false }
    case 'on':
      return {
        text: `${lead} Pro is on, but from before Downscaling came: Raven Suite renews it by itself within three days while the PC is online, and PSP-Controller then finds it.${instead}`,
        tone: 'warn',
        about: false,
      }
    default:
      return {
        text: `${lead} Supporters switch it on in Raven Suite, the app that installs PSP-Controller: open its Pro page and enter the key. PSP-Controller then finds it by itself.${instead}`,
        tone: 'warn',
        about: true,
      }
  }
}

export function fps(value: number): string {
  return value >= 10 ? value.toFixed(0) : value.toFixed(1)
}

export function ms(value: number | null | undefined): string {
  if (value == null) return '-'
  return value >= 10 ? `${value.toFixed(0)} ms` : `${value.toFixed(1)} ms`
}

/** The stick's push from the middle, -1..1 each way, as the PSP reports it (0..255). */
export function stickVector(lx: number, ly: number): [number, number] {
  const axis = (v: number) => Math.max(-1, Math.min(1, (v - 128) / 127))
  return [axis(lx), axis(ly)]
}

/** The PSP's 16-bit colour from 8-bit channels: its 5650 layout, red in the low five bits,
 *  green in the middle six, blue in the high five (src-tauri/src/scale.rs, psp_colour). */
export function pspColour(r: number, g: number, b: number): number {
  return ((b >> 3) << 11) | ((g >> 2) << 5) | (r >> 3)
}

/** The PSP's 16-bit pixels (little endian, red in the low bits) into RGBA for a canvas. */
export function pspToRgba(src: ArrayBuffer, out: Uint8ClampedArray): void {
  const px = new Uint16Array(src)
  const n = Math.min(px.length, out.length >> 2)
  for (let i = 0; i < n; i++) {
    const p = px[i]
    const r = p & 31
    const g = (p >> 5) & 63
    const b = p >> 11
    out[i * 4] = (r << 3) | (r >> 2)
    out[i * 4 + 1] = (g << 2) | (g >> 4)
    out[i * 4 + 2] = (b << 3) | (b >> 2)
    out[i * 4 + 3] = 255
  }
}

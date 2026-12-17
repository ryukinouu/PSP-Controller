// A stand-in for the Rust core in the browser preview (`npm run dev` in a browser, and
// `npm run shots`): the real built-in profiles and keys (sample-setup.json, kept current by a
// test in src-tauri/src/commands.rs), a made-up PSP, made-up games' windows, and a picture
// drawn here. Nothing is sent anywhere. The address picks a scene and the profile in use:
//   ?scene=playing (the default) | stopped | searching | driver | refused | menu | nopad | usb | oldapp | allow
//   &system=windows (the default) | linux | macos, &session=wayland (Linux)
//   &profile=keyboard-wasd (the default) | keyboard-arrows | gamepad | mouse | ...
//   &pro=base (the default: the base version, which has no Pro feature in it) | downscaling (the Pro
//        version, Raven Suite Pro on, with Downscaling) | none | expired | unconfirmed | old
//   &filter=downscaling | area | bilinear | ... (the profile's scaling; the default: as it comes)
// (nopad: playing, with the gamepad's driver missing. usb: the PSP in USB mode, with no
// PSP-Controller on its memory stick. oldapp: connected to an older PSP-Controller on the PSP.
// allow: what the system has to allow first, on Linux the udev rules with the PSP on the cable,
// on macOS the two permissions. pro=none, expired, unconfirmed and old are the Pro version too:
// without Pro, with Pro paused, with an entitlement that does not count, and with Pro on from
// before Downscaling.)

import { pspColour } from './format.ts'
import sampleJson from './sample-setup.json'
import { BTN, type Choice, type Profile, type Setup, type Status, type WindowInfo } from './types.ts'

const sample = sampleJson as unknown as Setup
const query = new URLSearchParams(location.search)
const scene = query.get('scene') ?? 'playing'
const playingScene = scene === 'playing' || scene === 'nopad'

const setup: Setup = structuredClone(sample)
setup.demo = false
const systemQuery = query.get('system')
setup.system = systemQuery === 'linux' || systemQuery === 'macos' ? systemQuery : 'windows'
setup.wayland = setup.system === 'linux' && query.get('session') === 'wayland'
setup.current = query.get('profile') ?? 'keyboard-wasd'
setup.choice = { kind: 'window', program: 'Starfall.exe', title: 'Starfall Tactics', folder: 'Starfall Tactics' }
const filterQuery = query.get('filter')
if (filterQuery) for (const p of setup.profiles) if (p.id === setup.current) p.filter = filterQuery as Profile['filter']
setup.games = [{ key: 'starfall tactics\\starfall.exe', program: 'Starfall.exe', folder: 'Starfall Tactics', title: 'Starfall Tactics', profile: setup.current }]

// Made-up games and programs.
const windows: WindowInfo[] = [
  { id: 1, title: 'Starfall Tactics', program: 'Starfall.exe', folder: 'Starfall Tactics', pid: 4120, width: 1920, height: 1080, minimized: false },
  { id: 2, title: 'Lantern Keep', program: 'Game.exe', folder: 'Lantern Keep', pid: 5304, width: 816, height: 624, minimized: false },
  { id: 3, title: 'Untitled - Notepad', program: 'notepad.exe', folder: 'System32', pid: 7712, width: 1100, height: 700, minimized: false },
  { id: 4, title: 'Steam', program: 'steamwebhelper.exe', folder: 'cef.win7x64', pid: 2208, width: 1280, height: 800, minimized: true },
]

let buttons = playingScene ? BTN.cross | BTN.right : 0
let stick: [number, number] = playingScene ? [214, 128] : [128, 128]
let playing = playingScene || scene === 'menu'
const proQuery = query.get('pro') ?? 'base'
const pro: Status['pro'] = {
  build: proQuery !== 'base',
  standing: proQuery === 'downscaling' || proQuery === 'old' ? 'on' : (['none', 'expired', 'unconfirmed'].includes(proQuery) ? proQuery : 'none') as Status['pro']['standing'],
  downscaling: proQuery === 'downscaling',
}
if (proQuery !== 'base') setup.version += ' Pro'
/** The ViGEmBus setup, acted out (Install ViGEmBus in the nopad scene). */
let vigemSetup: Status['vigemSetup'] = ''
let vigemInstalled = false
/** PSP-Controller copied to the memory stick (Copy to the PSP in the usb scene). */
let pspAppCopied = false
/** What the system had to allow was allowed (the button in the allow scene). */
let allowed = false
let allowing = false

/** What the system has to allow first (the allow scene), as src-tauri/src/access.rs words it. */
function needs(): Status['needs'] {
  if (scene !== 'allow' || allowed) return []
  if (setup.system === 'linux') {
    return [
      {
        id: 'rules',
        text:
          'Linux lets only the administrator talk to the PSP over USB and make the virtual keyboard, mouse and controller that press the game’s keys. ' +
          'Allow it once for the person at this computer: the system asks for the administrator’s password.',
        action: 'Allow it',
      },
    ]
  }
  if (setup.system !== 'macos') return []
  const again = 'macOS asks for this again after each update of PSP-Controller.'
  return [
    {
      id: 'accessibility',
      text: `macOS lets PSP-Controller press keys and move the mouse only once it is switched on in System Settings, under Privacy & Security, Accessibility. ${again}`,
      action: 'Open Settings',
    },
    {
      id: 'screen',
      text: `macOS lets PSP-Controller see the game’s window and hear its sound only once it is switched on in System Settings, under Privacy & Security, Screen & System Audio Recording, and PSP-Controller is started again. ${again}`,
      action: 'Open Settings',
    },
  ]
}
let t = 0

function profile(): Profile {
  return setup.profiles.find((p) => p.id === setup.current) ?? setup.profiles[0]
}

function usesPad(p: Profile): boolean {
  const pad = (m: string | null) => m === 'padLeft' || m === 'padRight'
  return pad(p.stick) || pad(p.selectStick) || [...Object.values(p.buttons), ...Object.values(p.combos), ...p.stickKeys].some((k) => k.startsWith('Pad'))
}

const same = (a: string, b: string | undefined) => a.toLowerCase() === (b ?? '').toLowerCase()

/** As settings.rs: the chosen game's program is remembered with the profile in use. */
function remember() {
  const c = setup.choice
  if (c?.kind !== 'window') return
  const key = c.folder ? `${c.folder.toLowerCase()}\\${c.program.toLowerCase()}` : c.program.toLowerCase()
  setup.games = [...setup.games.filter((g) => g.key !== key), { key, program: c.program, folder: c.folder ?? '', title: c.title, profile: setup.current }]
}

function heldKeys(): string[] {
  if (!playing || scene === 'menu') return []
  const p = profile()
  const held = Object.entries(BTN)
    .filter(([, bit]) => buttons & bit)
    .map(([name]) => p.buttons[name])
    .filter(Boolean)
  if (p.stick === 'keys' && stick[0] > 180) held.push(p.stickKeys[3])
  return [...new Set(held)]
}

function status(): Status {
  t += 1
  const connected = ['playing', 'stopped', 'menu', 'nopad', 'oldapp'].includes(scene) || (scene === 'allow' && (allowed || setup.system !== 'linux'))
  const pad = usesPad(profile()) ? (scene === 'nopad' && !vigemInstalled ? 'missing' : playing ? 'on' : 'ready') : 'unused'
  const base: Status = {
    connection: connected
      ? 'connected'
      : scene === 'driver'
        ? 'noDriver'
        : scene === 'allow'
          ? 'noAccess'
          : scene === 'refused'
            ? 'refused'
            : scene === 'usb'
              ? 'otherMode'
              : 'searching',
    message:
      scene === 'refused'
        ? 'PSP-Projector is running. PSP-Controller cannot use the PSP at the same time: close PSP-Projector to go on.'
        : scene !== 'usb'
          ? ''
          : pspAppCopied
            ? 'PSP-Controller 0.2.0 is on the PSP now, under Game. Leave USB mode, then start it on the PSP.'
            : "PSP-Controller is not on the PSP's memory stick (D:) yet. Copy it there, then leave USB mode and start it on the PSP.",
    demo: false,
    others: scene === 'refused' ? ['PSP-Projector'] : [],
    psp: connected
      ? { version: 1, usbSpeed: 2, model: 2, session: 1, appVersion: 0x100, maxMessage: 294912, width: 480, height: 272, pixelFormat: 1, audio: true, takeover: 0 }
      : null,
    pspStats: connected
      ? {
          pspTimeUs: 0,
          framesReceived: 0,
          framesShown: 0,
          bytesReceived: 0,
          fpsX10: playing ? 592 : 0,
          decodeUs: 2100,
          drawUs: 900,
          audioMs: 46,
          audioUnderruns: 0,
          audioDropped: 0,
          latencyMs: 41,
          latencySamples: 12,
          battery: 84,
          flags: 0,
          rxChunk: 32768,
          rxErrors: 0,
        }
      : null,
    pingMs: connected ? 0.9 : null,
    playing,
    profileId: setup.current,
    choice: setup.choice,
    target: connected ? windows[0] : null,
    targetNote: '',
    inFront: playing,
    keysAllowed: playing,
    pad,
    padMessage: '',
    input: { seq: t, pspTimeUs: 0, buttons: scene === 'menu' ? 0 : buttons, downs: 0, lx: stick[0], ly: stick[1], flags: scene === 'menu' ? 2 : 0, frameShown: 0 },
    heldKeys: heldKeys(),
    pictureOn: playing,
    pictureError: '',
    soundOn: playing,
    soundError: '',
    soundNote: playing && setup.choice?.kind === 'screen' && setup.system !== 'windows' ? 'The PSP plays everything this computer plays' : '',
    needs: needs(),
    pc: playing
      ? {
          captureFps: 60,
          sentFps: 59.6,
          sourceWidth: 1920,
          sourceHeight: 1080,
          scaleMs: 4.1,
          encodeMs: 0.4,
          frameKb: 18.6,
          mbPerS: 1.2,
          tiles: { fill: 61, rle: 88, pal4: 140, pal8: 31, raw: 0 },
          soundPerS: 100,
        }
      : { captureFps: 0, sentFps: 0, sourceWidth: 0, sourceHeight: 0, scaleMs: 0, encodeMs: 0, frameKb: 0, mbPerS: 0, tiles: { fill: 0, rle: 0, pal4: 0, pal8: 0, raw: 0 }, soundPerS: 0 },
    previewSeq: playing ? 1 : 0,
    keyLog: [],
    driverBusy: allowing,
    vigemSetup,
    pro,
    pspAppNote:
      scene === 'oldapp'
        ? 'The PSP has PSP-Controller 0.1.0, and this program brings 0.2.0. To update it, quit PSP-Controller on the PSP and turn on USB mode: the new one is copied over by itself.'
        : '',
    canCopyPspApp: scene === 'usb' && !pspAppCopied,
  }
  return base
}

export async function invoke<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  const answer = (value: unknown) => structuredClone(value) as T
  switch (command) {
    case 'get_setup':
      return answer(setup)
    case 'get_status':
      return answer(status())
    case 'set_profile':
      setup.current = String(args.id)
      remember()
      return answer(setup)
    case 'save_profile': {
      const p = args.profile as Profile
      setup.profiles = setup.profiles.map((o) => (o.id === p.id ? p : o))
      if (setup.builtinIds.includes(p.id) && !setup.changed.includes(p.id)) setup.changed.push(p.id)
      return answer(setup)
    }
    case 'new_profile': {
      const from = setup.profiles.find((p) => p.id === args.from) ?? setup.profiles[0]
      const id = String(args.name).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'profile'
      setup.profiles.push({ ...structuredClone(from), id, name: String(args.name), builtin: false })
      setup.current = id
      remember()
      return answer(setup)
    }
    case 'remove_profile': {
      const id = String(args.id)
      if (setup.builtinIds.includes(id)) {
        const original = sample.profiles.find((p) => p.id === id)!
        setup.profiles = setup.profiles.map((p) => (p.id === id ? structuredClone(original) : p))
        setup.changed = setup.changed.filter((c) => c !== id)
      } else {
        setup.profiles = setup.profiles.filter((p) => p.id !== id)
        setup.games = setup.games.filter((g) => g.profile !== id)
        if (setup.current === id) setup.current = setup.defaultId
      }
      return answer(setup)
    }
    case 'set_keys_only_to_game':
      setup.keysOnlyToGame = Boolean(args.on)
      return answer(setup)
    case 'list_windows':
      return answer(windows)
    case 'choose': {
      const choice = args.choice as Choice | null
      if (choice?.kind === 'window') {
        const game = setup.games.find((g) => same(g.program, choice.program) && same(g.folder, choice.folder))
        if (game) setup.current = game.profile
      }
      setup.choice = choice
      remember()
      return answer(setup)
    }
    case 'forget_game':
      setup.games = setup.games.filter((g) => g.key !== args.key)
      return answer(setup)
    case 'open_vigem_page':
    case 'open_pro_page':
      return answer(null)
    case 'install_vigem':
      // The setup acted out: a download, Windows' question, and the driver found.
      vigemSetup = 'downloading'
      await new Promise((done) => setTimeout(done, 1500))
      vigemSetup = 'installing'
      await new Promise((done) => setTimeout(done, 2000))
      vigemSetup = ''
      vigemInstalled = true
      return answer('ViGEmBus is installed. PSP-Controller plugs in the virtual controller while you play.')
    case 'set_playing':
      playing = Boolean(args.on)
      return answer(null)
    case 'setup_driver':
      return answer('WinUSB is set up for the PSP.')
    case 'allow':
      allowing = true
      await new Promise((done) => setTimeout(done, 1200))
      allowing = false
      if (setup.system === 'linux') allowed = true
      return answer(setup.system === 'linux' ? 'Allowed: PSP-Controller may use the PSP and press the game’s keys from now on.' : 'Switch PSP-Controller on in the list that opened.')
    case 'copy_psp_app':
      await new Promise((done) => setTimeout(done, 800))
      pspAppCopied = true
      return answer('PSP-Controller 0.2.0 is on the PSP now.')
    case 'demo_button': {
      const bit = BTN[String(args.button)] ?? 0
      buttons = args.down ? buttons | bit : buttons & ~bit
      return answer(null)
    }
    case 'demo_stick':
      stick = [Number(args.x), Number(args.y)]
      return answer(null)
    default:
      throw new Error(`The preview does not know ${command}.`)
  }
}

/** A pixel-art scene the size of the PSP's screen, in the PSP's 16-bit colours: what the
 *  preview shows. */
export async function preview(): Promise<ArrayBuffer> {
  const W = 480
  const H = 272
  const px = new Uint16Array(W * H)
  const c = pspColour
  const rect = (x: number, y: number, w: number, h: number, colour: number) => {
    for (let j = Math.max(0, y); j < Math.min(H, y + h); j++) px.fill(colour, j * W + Math.max(0, x), j * W + Math.min(W, x + w))
  }
  // sky, in bands
  const sky = [c(36, 52, 96), c(48, 70, 122), c(64, 92, 150), c(88, 120, 176), c(120, 150, 196)]
  sky.forEach((colour, i) => rect(0, i * 30, W, 30, colour))
  rect(380, 26, 28, 28, c(250, 226, 160))
  // far hills and near ground
  for (let x = 0; x < W; x += 4) {
    const h = 40 + Math.round(18 * Math.sin(x / 37) + 10 * Math.sin(x / 13))
    rect(x, 170 - h, 4, h, c(58, 84, 110))
  }
  rect(0, 150, W, 122, c(70, 128, 74))
  for (let y = 150; y < H; y += 8) for (let x = (y / 8) % 2 ? 0 : 8; x < W; x += 16) rect(x, y, 4, 4, c(84, 146, 86))
  // a path and a little house
  rect(200, 150, 48, 122, c(170, 140, 96))
  rect(300, 108, 72, 52, c(196, 168, 128))
  rect(292, 96, 88, 14, c(150, 64, 64))
  rect(328, 132, 16, 28, c(90, 60, 40))
  // the party
  const hero = (x: number, y: number, body: number, hair: number) => {
    rect(x, y, 12, 6, hair)
    rect(x + 2, y + 6, 8, 6, c(238, 196, 160))
    rect(x, y + 12, 12, 10, body)
    rect(x + 2, y + 22, 3, 6, c(60, 50, 60))
    rect(x + 7, y + 22, 3, 6, c(60, 50, 60))
  }
  hero(212, 176, c(200, 70, 90), c(240, 220, 120))
  hero(230, 190, c(70, 110, 200), c(90, 60, 40))
  hero(196, 196, c(90, 170, 110), c(220, 120, 60))
  // a dialogue box
  rect(24, 214, 432, 48, c(16, 20, 32))
  rect(26, 216, 428, 2, c(244, 114, 182))
  for (let i = 0; i < 3; i++) rect(40, 228 + i * 10, 260 - i * 60, 4, c(220, 224, 236))
  return px.buffer
}

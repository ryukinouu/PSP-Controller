// What the Rust core sends (src-tauri/src/commands.rs, engine.rs, profiles.rs), as TypeScript.

export type StickMode = 'keys' | 'mouse' | 'padLeft' | 'padRight' | 'off'
/** How the picture is made smaller: area (exact averages), nearest, or downscaling (Downscaling,
 *  which comes with Raven Suite Pro). */
export type Filter = 'area' | 'nearest' | 'downscaling'

export interface Profile {
  id: string
  name: string
  builtin: boolean
  /** Button name -> what it presses (a key, a mouse button, a controller button; '' for nothing). */
  buttons: Record<string, string>
  /** SELECT held + button name -> what it presses. */
  combos: Record<string, string>
  stick: StickMode
  /** What the stick does while SELECT is held (null: the same). */
  selectStick: StickMode | null
  /** Up, down, left, right. */
  stickKeys: [string, string, string, string]
  /** Percent, for the stick as keys. */
  deadZone: number
  /** Percent, for the mouse and the controller's sticks. */
  analogDeadZone: number
  mouseSpeed: number
  /** 0..100. */
  mouseAccel: number
  minHoldMs: number
  selectHoldMs: number
  picture: boolean
  sound: boolean
  filter: Filter
  fill: boolean
  maxFps: number
  notes: string
}

export type Choice = { kind: 'window'; program: string; title: string; folder?: string } | { kind: 'screen' } | { kind: 'test' }

export interface KeyName {
  code: string
  label: string
  group: 'key' | 'mouse' | 'pad'
}

/** A game's program and the profile it was last played with. */
export interface Game {
  key: string
  program: string
  folder: string
  title: string
  profile: string
}

export interface Setup {
  profiles: Profile[]
  builtinIds: string[]
  changed: string[]
  defaultId: string
  current: string
  choice: Choice | null
  games: Game[]
  keysOnlyToGame: boolean
  keys: KeyName[]
  buttons: string[]
  version: string
  demo: boolean
  /** Where to get the ViGEmBus driver. */
  vigemPage: string
  /** The system the app runs on: a few things are worded by it. */
  system: System
  /** A Wayland session (Linux): only the windows of X11 programs can be listed; anything else
   *  is picked in the desktop's own dialog. */
  wayland: boolean
}

export type System = 'windows' | 'linux' | 'macos'

/** Something the system has to allow before the PSP, the keys or the picture work
 *  (src-tauri/src/access.rs): what, and the name of the button that asks for it. */
export interface Need {
  id: string
  text: string
  action: string
}

export interface WindowInfo {
  id: number
  title: string
  program: string
  /** The program's folder's name. */
  folder: string
  pid: number
  width: number
  height: number
  minimized: boolean
}

export interface HelloReply {
  version: number
  usbSpeed: number
  model: number
  session: number
  appVersion: number
  maxMessage: number
  width: number
  height: number
  pixelFormat: number
  audio: boolean
  takeover: number
}

export interface Input {
  seq: number
  pspTimeUs: number
  buttons: number
  downs: number
  lx: number
  ly: number
  flags: number
  frameShown: number
}

export interface PspStats {
  pspTimeUs: number
  framesReceived: number
  framesShown: number
  bytesReceived: number
  fpsX10: number
  decodeUs: number
  drawUs: number
  audioMs: number
  audioUnderruns: number
  audioDropped: number
  latencyMs: number
  latencySamples: number
  battery: number | null
  flags: number
  rxChunk: number
  rxErrors: number
}

export interface TileCounts {
  fill: number
  rle: number
  pal4: number
  pal8: number
  raw: number
}

export interface PcStats {
  captureFps: number
  sentFps: number
  sourceWidth: number
  sourceHeight: number
  scaleMs: number
  encodeMs: number
  frameKb: number
  mbPerS: number
  tiles: TileCounts
  soundPerS: number
}

/** noAccess: the PSP is there, but Linux does not let this user open it yet (see needs). */
export type Connection = 'searching' | 'noDriver' | 'noAccess' | 'otherMode' | 'connecting' | 'connected' | 'refused'

/** The virtual Xbox controller (engine.rs, pad_state). */
export type PadState = 'unused' | 'checking' | 'missing' | 'unsupported' | 'ready' | 'on' | 'error' | 'demo'

export interface Status {
  connection: Connection
  message: string
  demo: boolean
  others: string[]
  psp: HelloReply | null
  pspStats: PspStats | null
  pingMs: number | null
  playing: boolean
  profileId: string
  choice: Choice | null
  target: WindowInfo | null
  targetNote: string
  inFront: boolean
  keysAllowed: boolean
  pad: PadState
  padMessage: string
  input: Input
  heldKeys: string[]
  pictureOn: boolean
  pictureError: string
  soundOn: boolean
  soundError: string
  /** Where the sound sent is not the game's own alone: what it is instead. */
  soundNote: string
  /** What the system has to allow first, each with its button. Empty on Windows. */
  needs: Need[]
  pc: PcStats
  previewSeq: number
  keyLog: string[]
  driverBusy: boolean
  /** The ViGEmBus setup started from the window: where it is. */
  vigemSetup: '' | 'downloading' | 'installing'
  /** Raven Suite Pro, as this program knows it (edition.rs). */
  pro: ProStatus
  /** While connected: the PSP's PSP-Controller is older than this program's, and how to
   *  update it (psp_app.rs). Empty otherwise. */
  pspAppNote: string
  /** The PSP is in USB mode and its memory stick has no PSP-Controller: offer to copy it. */
  canCopyPspApp: boolean
}

/** none: never switched on here; on; expired: not renewed for 30 days; unconfirmed: an
 *  entitlement that does not count on this PC. */
export type ProStanding = 'none' | 'on' | 'expired' | 'unconfirmed'

export interface ProStatus {
  /** This program is PSP-Controller's Pro version. The base version has no Pro feature in it:
   *  `standing` is then always none and nothing is unlocked. */
  build: boolean
  standing: ProStanding
  /** Pro unlocks Downscaling (control.downscaling). */
  downscaling: boolean
}

/** The PSP's buttons (proto.rs, btn). */
export const BTN: Record<string, number> = {
  select: 0x0001,
  start: 0x0008,
  up: 0x0010,
  right: 0x0020,
  down: 0x0040,
  left: 0x0080,
  l: 0x0100,
  r: 0x0200,
  triangle: 0x1000,
  circle: 0x2000,
  cross: 0x4000,
  square: 0x8000,
}

/** INPUTF_MENU: the PSP's own menu is open. */
export const INPUT_MENU = 2

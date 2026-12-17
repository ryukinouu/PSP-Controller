// The window's state: the setup (profiles, keys), the engine's status (asked for ten times a
// second), the windows to pick from, and the actions that change them.

import * as api from './api.ts'
import type { Choice, Profile, Setup, Status, WindowInfo } from './types.ts'

export const app = $state({
  setup: null as Setup | null,
  status: null as Status | null,
  windows: [] as WindowInfo[],
  /** A sentence to show for a moment (the driver setup's result, an error). */
  notice: '' as string,
  noticeTone: 'ok' as 'ok' | 'danger',
  /** The ViGEmBus setup from the window failed (not refused): its page is offered too. */
  vigemFailed: false,
  /** PSP-Controller is being copied to the PSP's memory stick. */
  copying: false,
})

export function currentProfile(): Profile | undefined {
  const s = app.setup
  return s?.profiles.find((p) => p.id === s.current)
}

let noticeTimer: ReturnType<typeof setTimeout> | undefined
export function notify(text: string, tone: 'ok' | 'danger' = 'ok') {
  app.notice = text
  app.noticeTone = tone
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => (app.notice = ''), 9000)
}

async function attempt<T>(work: () => Promise<T>): Promise<T | undefined> {
  try {
    return await work()
  } catch (e) {
    notify(String(e), 'danger')
    return undefined
  }
}

export async function start() {
  app.setup = (await attempt(api.getSetup)) ?? null
  await refreshWindows()
  const poll = async () => {
    const s = await attempt(api.getStatus)
    if (s) app.status = s
    setTimeout(poll, 100)
  }
  void poll()
}

export async function refreshWindows() {
  app.windows = (await attempt(api.listWindows)) ?? []
}

const keep = (s: Setup | undefined) => {
  if (s) app.setup = s
}

export const selectProfile = async (id: string) => keep(await attempt(() => api.setProfile(id)))
export const saveProfile = async (p: Profile) => keep(await attempt(() => api.saveProfile($state.snapshot(p) as Profile)))
export const newProfile = async (from: string, name: string) => keep(await attempt(() => api.newProfile(from, name)))
export const removeProfile = async (id: string) => keep(await attempt(() => api.removeProfile(id)))
export const setKeysOnlyToGame = async (on: boolean) => keep(await attempt(() => api.setKeysOnlyToGame(on)))
export const choose = async (choice: Choice | null) => keep(await attempt(() => api.choose(choice)))
export const forgetGame = async (key: string) => keep(await attempt(() => api.forgetGame(key)))
export const openVigemPage = () => attempt(api.openVigemPage)

export async function installVigem() {
  const said = await attempt(api.installVigem)
  if (!said) return
  const good = said.startsWith('ViGEmBus is installed')
  app.vigemFailed = !good && said.startsWith('ViGEmBus could not be installed')
  notify(said, good ? 'ok' : 'danger')
}
export const setPlaying = (on: boolean) => attempt(() => api.setPlaying(on))

export async function setupDriver() {
  const said = await attempt(api.setupDriver)
  if (said) notify(said, said.startsWith('WinUSB is set up') ? 'ok' : 'danger')
}

export async function allow(id: string) {
  const said = await attempt(() => api.allow(id))
  if (said) notify(said)
}

export async function copyPspApp() {
  app.copying = true
  const said = await attempt(api.copyPspApp)
  app.copying = false
  if (said) notify(said)
}

/** Changes one thing in the profile in use and saves it. */
export function editProfile(change: (p: Profile) => void) {
  const p = currentProfile()
  if (!p) return
  const copy = $state.snapshot(p) as Profile
  change(copy)
  // Shown at once, saved behind.
  app.setup!.profiles = app.setup!.profiles.map((o) => (o.id === copy.id ? copy : o))
  void saveProfile(copy)
}

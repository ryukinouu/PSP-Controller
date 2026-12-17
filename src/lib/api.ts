// Typed wrappers for the Rust core's commands (src-tauri/src/commands.rs).
//
// `npm run dev` opened in a plain browser has no core; a stand-in (demo.ts) answers instead, so
// the interface can be worked on, and its pictures taken, without building the app. A release
// build leaves it out.

import { convertFileSrc, invoke as coreInvoke } from '@tauri-apps/api/core'
import type { Choice, Profile, Setup, Status, WindowInfo } from './types.ts'

const demo = import.meta.env.DEV && !('__TAURI_INTERNALS__' in window) ? await import('./demo.ts') : null

const invoke = <T>(command: string, args?: Record<string, unknown>): Promise<T> =>
  demo ? demo.invoke<T>(command, args) : coreInvoke<T>(command, args)

export const getSetup = () => invoke<Setup>('get_setup')
export const getStatus = () => invoke<Status>('get_status')
export const setProfile = (id: string) => invoke<Setup>('set_profile', { id })
export const saveProfile = (profile: Profile) => invoke<Setup>('save_profile', { profile })
/** A new profile, a copy of `from`, made the one in use. */
export const newProfile = (from: string, name: string) => invoke<Setup>('new_profile', { from, name })
/** Deletes the player's profile, or puts a built-in one back as it came. */
export const removeProfile = (id: string) => invoke<Setup>('remove_profile', { id })
export const setKeysOnlyToGame = (on: boolean) => invoke<Setup>('set_keys_only_to_game', { on })
export const listWindows = () => invoke<WindowInfo[]>('list_windows')
/** The picture: a game's window (which picks the profile last used with its program), the
 *  whole screen, the test picture, or null for none. */
export const choose = (choice: Choice | null) => invoke<Setup>('choose', { choice })
/** Forgets which profile a game was played with. */
export const forgetGame = (key: string) => invoke<Setup>('forget_game', { key })
/** Opens ViGEmBus's download page in the browser (if the setup from the window fails). */
export const openVigemPage = () => invoke<void>('open_vigem_page')
/** Opens Raven Suite Pro's part of the website (raven-suite.com/#pro) in the browser. */
export const openProPage = () => invoke<void>('open_pro_page')
/** Downloads ViGEmBus 1.22.0 and installs it (Windows asks first); the sentence to show. */
export const installVigem = () => invoke<string>('install_vigem')
export const setPlaying = (on: boolean) => invoke<void>('set_playing', { on })
/** Copies PSP-Controller to the memory stick of the PSP in USB mode; the sentence to show. */
export const copyPspApp = () => invoke<string>('copy_psp_app')
/** Sets WinUSB up for the PSP (Windows asks for administrator rights); the sentence to show. */
export const setupDriver = () => invoke<string>('setup_driver')
/** Asks the system for what a notice names (Linux: the udev rules, with the system's password
 *  prompt; macOS: opens the pane of System Settings); the sentence to show. */
export const allow = (id: string) => invoke<string>('allow', { id })
/** The window's drawing of the PSP, pressed with the mouse (demo only). */
export const demoButton = (button: string, down: boolean) => invoke<void>('demo_button', { button, down })
export const demoStick = (x: number, y: number) => invoke<void>('demo_stick', { x, y })

/** Where the core answers with the picture last sent to the PSP: `http://pctl.localhost/` on
 *  Windows, `pctl://localhost/` on Linux and macOS (src-tauri/src/lib.rs). */
const previewUrl = demo ? '' : convertFileSrc('preview', 'pctl')

/** The picture last sent to the PSP: 480 x 272 pixels in the PSP's 16-bit colours (red in the
 *  low five bits), little endian. */
export async function preview(): Promise<ArrayBuffer> {
  if (demo) return demo.preview()
  const response = await fetch(previewUrl, { cache: 'no-store' })
  return response.arrayBuffer()
}

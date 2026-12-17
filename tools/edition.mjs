// Which PSP-Controller is being built: the base version (this repository), or the Pro version,
// which is this tree with the folder pro/ in it (see README, Licence). The build tools ask
// here, so the same commands build either: with pro/ there they pass cargo the feature `pro`.
// RAVEN_BASE=1 builds the base version from a tree that has pro/.
import { existsSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

export const root = fileURLToPath(new URL('..', import.meta.url))

/** The Pro version is being built. */
export const pro = existsSync(new URL('../pro/src', import.meta.url)) && process.env.RAVEN_BASE !== '1'

/** What cargo (or `tauri build` and `tauri dev`, which hand it on) is given for the version. */
export const features = pro ? ['--features', 'pro'] : []

/** "Pro version" or "base version", for a line that says what was built. */
export const name = pro ? 'Pro version' : 'base version'

// Tauri's command line (`npm run tauri -- dev`, `npm run exe`, `npm run bundle`), with the
// version to build worked out here (tools/edition.mjs): `build` and `dev` of a tree that has the
// folder pro/ make the Pro version.
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { features, name, root } from './edition.mjs'

const cli = fileURLToPath(new URL('../node_modules/@tauri-apps/cli/tauri.js', import.meta.url))
const args = process.argv.slice(2)
const builds = args[0] === 'build' || args[0] === 'dev'
if (builds) {
  // Before a `--`, which hands the rest to cargo or to the app.
  const rest = args.indexOf('--')
  args.splice(rest < 0 ? args.length : rest, 0, ...features)
  console.log(`PSP-Controller: the ${name}`)
}
const done = spawnSync(process.execPath, [cli, ...args], { cwd: root, stdio: 'inherit' })
process.exit(done.status ?? 1)

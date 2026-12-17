// cargo in src-tauri, for the version this tree is (tools/edition.mjs): `npm run test:core`
// runs the core's tests, and in a tree that has the folder pro/ the Pro version's with them.
//   npm run test:core                      cargo test
//   npm run test:core -- -- --ignored      cargo test -- --ignored
//   node tools/cargo.mjs clippy --all-targets
import { spawnSync } from 'node:child_process'
import { join } from 'node:path'
import { features, name, root } from './edition.mjs'

const [command, ...rest] = process.argv.slice(2)
if (!command) {
  console.error('Which cargo command? For example: node tools/cargo.mjs test')
  process.exit(1)
}
console.log(`PSP-Controller: the ${name}`)
const done = spawnSync('cargo', [command, ...features, ...rest], { cwd: join(root, 'src-tauri'), stdio: 'inherit' })
process.exit(done.status ?? 1)

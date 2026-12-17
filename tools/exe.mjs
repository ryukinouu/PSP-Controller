// After `tauri build --no-bundle` (tools/tauri.mjs): copies the program to out/PSP-Controller.exe,
// the name it is released under. The build's folder is cargo's target directory
// (.cargo/config.toml can move it), so cargo is asked where that is.
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const metadata = JSON.parse(
  execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps'], { cwd: join(root, 'src-tauri'), maxBuffer: 64 * 1024 * 1024 }).toString(),
)
const built = join(metadata.target_directory, 'release', 'psp-controller.exe')
const out = join(root, 'out', 'PSP-Controller.exe')
mkdirSync(join(root, 'out'), { recursive: true })
copyFileSync(built, out)
console.log(`${out} (${(statSync(out).size / (1024 * 1024)).toFixed(1)} MB)`)

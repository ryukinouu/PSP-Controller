// Tries the built program from end to end with its pretend PSP (`--demo`): starts
// out/PSP-Controller.exe with its window off the screen and works it through WebView2's
// debugging port the way a person would. The pretend PSP decodes every picture with the PSP's
// own decoder, and the keys are only written down: nothing is pressed on this computer and no
// other window is looked at.
//   npm run exe && npm run e2e
// A picture of the window is left in out/e2e.
import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const exe = join(root, 'out', 'PSP-Controller.exe')
const shots = join(root, 'out', 'e2e')
const PORT = 9351

if (!existsSync(exe)) {
  console.error('out/PSP-Controller.exe is not there. Build it first: npm run exe')
  process.exit(1)
}
const work = mkdtempSync(join(tmpdir(), 'psp-controller-e2e-'))
rmSync(shots, { recursive: true, force: true })
mkdirSync(shots, { recursive: true })

let failures = 0
function check(what, ok, detail = '') {
  if (!ok) failures += 1
  console.log(`${ok ? '  ok  ' : 'FAILED'} ${what}${!ok && detail !== '' ? `\n         ${detail}` : ''}`)
}
const sleep = (ms) => new Promise((done) => setTimeout(done, ms))

const child = spawn(exe, ['--demo', '--offscreen'], {
  env: {
    ...process.env,
    PSP_CONTROLLER_DATA: join(work, 'settings'),
    PSP_CONTROLLER_LOG: join(work, 'log.txt'),
    WEBVIEW2_USER_DATA_FOLDER: join(work, 'webview'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
  },
  stdio: 'ignore',
})

try {
  let target
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(200)
    try {
      target = (await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json()).find((t) => t.type === 'page')
    } catch {
      // Not listening yet.
    }
  }
  if (!target) throw new Error('The program did not open a window.')
  const socket = new WebSocket(target.webSocketDebuggerUrl)
  await new Promise((done, fail) => {
    socket.onopen = done
    socket.onerror = fail
  })
  const waiting = new Map()
  let last = 0
  socket.onmessage = (event) => {
    const message = JSON.parse(event.data)
    const pending = waiting.get(message.id)
    if (!pending) return
    waiting.delete(message.id)
    if (message.error) pending.fail(new Error(message.error.message))
    else pending.done(message.result)
  }
  const send = (method, params = {}) =>
    new Promise((done, fail) => {
      last += 1
      waiting.set(last, { done, fail })
      socket.send(JSON.stringify({ id: last, method, params }))
    })
  async function run(expression) {
    const result = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text)
    return result.result.value
  }
  async function until(expression, what, ms = 15_000) {
    const end = Date.now() + ms
    while (Date.now() < end) {
      // Not there yet (the page may still be loading) counts as not yet.
      if (await run(`(() => { try { return Boolean(${expression}) } catch { return false } })()`)) {
        check(what, true)
        return true
      }
      await sleep(50)
    }
    check(what, false, `waited ${ms / 1000} s for ${expression}`)
    return false
  }
  const text = () => run('document.body.innerText')
  const click = (label) =>
    run(`(() => { const b = [...document.querySelectorAll('button')].find((b) => b.innerText.trim() === ${JSON.stringify(label)}); b?.click(); return !!b })()`)
  // The drawing's buttons, in the order the drawing has them.
  const HITS = ['l', 'r', 'up', 'down', 'left', 'right', 'triangle', 'circle', 'cross', 'square', 'select', 'start']
  const press = (name, down) =>
    run(`document.querySelectorAll('.hit')[${HITS.indexOf(name)}].dispatchEvent(new PointerEvent('${down ? 'pointerdown' : 'pointerup'}', { bubbles: true }))`)
  // The middle of the PSP's screen in the window: the test picture's square.
  const middle = () => pixel(240, 136)
  const pixel = (x, y) =>
    run(`(() => { const c = document.querySelector('.screen canvas'); if (!c || c.classList.contains('hidden')) return null; return [...c.getContext('2d').getImageData(${x}, ${y}, 1, 1).data] })()`)
  // Within what the PSP's 16 bits can hold of the colour drawn.
  const near = (got, rgb) => !!got && Math.abs(got[0] - (rgb >> 16)) <= 10 && Math.abs(got[1] - ((rgb >> 8) & 255)) <= 6 && Math.abs(got[2] - (rgb & 255)) <= 10

  await until(`document.body.innerText.includes('PSP-3000 connected')`, 'the pretend PSP connects')
  check('the demo says what it is', (await text()).includes('Demo: a pretend PSP'))
  check('the arrow keys are the profile at first', (await run(`document.querySelector('.profile select').value`)) === 'keyboard-arrows')
  const chips = await run(`[...document.querySelectorAll('.chip')].map((c) => c.innerText).join(' ')`)
  check('its keys are drawn by the buttons', chips.startsWith('Shift Space ↑ ← ↓ → V X Z C Esc Enter'), chips)

  await run(`(() => { const s = document.querySelector('select[aria-label="The picture to send"]'); s.value = 'test'; s.dispatchEvent(new Event('change', { bubbles: true })) })()`)
  check('Start playing is there', await click('Start playing'))
  await until(`document.querySelector('.screen canvas:not(.hidden)')`, 'the picture shows')
  await sleep(500)
  const before = await middle()
  check('the test picture reaches the pretend PSP (square dark)', before && before[0] < 60, JSON.stringify(before))
  // The PSP's colours (red in the low bits) read the right way round: the test picture's
  // pink is pink and its light blue light blue, not changed over.
  const pink = await pixel(56, 44)
  const blue = await pixel(128, 44)
  const edge = await pixel(212, 136)
  check('pink is pink and blue is blue', near(pink, 0xf472b6) && near(blue, 0x38bdf8) && near(edge, 0xf472b6), JSON.stringify([pink, blue, edge]))

  await press('cross', true)
  await until(`document.body.innerText.includes('KeyZ down')`, 'Cross presses Z')
  await until(`document.querySelector('.chip.lit')?.innerText === 'Z'`, 'the Z key lights up')
  const started = Date.now()
  await until(
    `(() => { const c = document.querySelector('.screen canvas'); const d = c.getContext('2d').getImageData(240, 136, 1, 1).data; return d[0] === 255 && d[1] === 255 })()`,
    'the square turns white on the PSP while Cross is held',
  )
  console.log(`         (white in the window ${Date.now() - started} ms after Z went down; the window looks ten times a second)`)
  await press('cross', false)
  await until(`document.body.innerText.includes('KeyZ up')`, 'letting go lets go of Z')

  // SELECT tapped is Esc; SELECT + L is Q, not Shift.
  await press('select', true)
  await sleep(60)
  await press('l', true)
  await sleep(80)
  await press('l', false)
  await sleep(40)
  await press('select', false)
  await until(`document.body.innerText.includes('KeyQ up')`, 'SELECT + L presses Q')
  const log = await run(`document.querySelector('.log .keys')?.innerText ?? ''`)
  check('SELECT + L presses neither Shift nor Esc', !log.includes('ShiftLeft') && !log.includes('Escape'), log)

  // A key changed in the profile is used at once.
  await run(`document.querySelectorAll('button.key')[4].click()`)
  await until(`document.querySelector('button.key.listening')`, 'a key slot waits for a key')
  await run(`window.dispatchEvent(new KeyboardEvent('keydown', { code: 'Enter', key: 'Enter', bubbles: true }))`)
  await until(`document.querySelectorAll('button.key')[4].innerText === 'Enter'`, 'Cross is now Enter')
  await press('cross', true)
  await until(`document.body.innerText.includes('Enter down')`, 'Cross presses Enter')
  await press('cross', false)
  await until(`document.body.innerText.includes('Enter up')`, 'and lets go of it')
  check('the changed profile can be put back', await click('Put back as it came'))
  await until(`document.querySelectorAll('button.key')[4].innerText === 'Z'`, 'Cross is Z again')

  // The other profiles and back while playing (on the first real PSP the app hung here).
  const profile = async (id) => {
    await run(`(() => { const s = document.querySelector('.profile select'); s.value = '${id}'; s.dispatchEvent(new Event('change', { bubbles: true })) })()`)
    await until(`document.querySelector('.profile select').value === '${id}' && document.body.innerText.includes('PSP-3000 connected')`, `the profile changes to ${id} while playing`)
  }
  await profile('keyboard-wasd')
  await until(`document.querySelector('.chip')?.innerText === 'Q'`, 'the WASD keys are drawn')
  // The gamepad: its state is written down (the demo plugs no controller in).
  await profile('gamepad')
  await until(`document.body.innerText.includes('Demo: the controller’s moves are written down')`, 'the window says what the demo does with the controller')
  await press('cross', true)
  await until(`document.querySelector('.log .keys')?.innerText.includes('pad A')`, 'Cross is the controller’s A')
  await until(`document.querySelector('.chip.lit')?.innerText === 'Pad A'`, 'and Pad A lights up')
  await press('cross', false)
  await until(`document.querySelector('.log .keys')?.innerText.endsWith('pad rest')`, 'letting go puts the controller at rest')
  // The mouse: L turns the wheel.
  await profile('mouse')
  await press('l', true)
  await sleep(60)
  await press('l', false)
  await until(`document.querySelector('.log .keys')?.innerText.includes('wheel +1')`, 'L turns the wheel up')
  // The mouse with W A S D, for 3D games: R is the left click, Triangle turns the wheel down.
  await profile('mouse-wasd')
  await press('r', true)
  await until(`document.querySelector('.log .keys')?.innerText.includes('MouseLeft down')`, 'R is the left click')
  await press('r', false)
  await until(`document.querySelector('.log .keys')?.innerText.includes('MouseLeft up')`, 'and lets go of it')
  await press('triangle', true)
  await sleep(60)
  await press('triangle', false)
  await until(`document.querySelector('.log .keys')?.innerText.includes('wheel -1')`, 'Triangle turns the wheel down')
  await profile('keyboard-arrows')
  await until(`document.querySelector('.chip')?.innerText === 'Shift'`, 'the arrow keys are back')

  await until(`/On the PSP\\s+[1-9]/.test(document.body.innerText)`, 'the pretend PSP reports its pictures a second')
  const shot = await send('Page.captureScreenshot', { format: 'png' })
  writeFileSync(join(shots, 'demo.png'), Buffer.from(shot.data, 'base64'))

  check('Stop is there', await click('Stop'))
  await until(`document.querySelector('.screen .words')?.innerText.includes('Ready')`, 'the PSP is told to stop')
  socket.close()

  // The log (PSP_CONTROLLER_LOG): what happened, in order, with the time in front.
  await sleep(300)
  const lines = readFileSync(join(work, 'log.txt'), 'utf8').trim().split(/\r?\n/)
  const expected = [
    'started (demo), profile: Keyboard: arrow keys',
    'connected: PSP-3000',
    'the picture: the test picture',
    'playing',
    'the picture: the test picture, 60 a second',
    'profile: Keyboard: WASD',
    'profile: Gamepad: Xbox controller',
    'profile: Mouse',
    'profile: Mouse and WASD: 3D games',
    'profile: Keyboard: arrow keys',
    'stopped playing',
  ]
  let at = -1
  const missing = []
  for (const part of expected) {
    const i = lines.findIndex((l, n) => n > at && l.includes(part))
    if (i < 0) missing.push(part)
    else at = i
  }
  const stamped = lines.every((l) => /^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d{3} /.test(l))
  check(
    'the log has the start, the connection, the picture, the profiles and the stop, in order',
    missing.length === 0 && stamped,
    `missing ${JSON.stringify(missing)}:\n         ${lines.join('\n         ')}`,
  )
  writeFileSync(join(shots, 'log.txt'), lines.join('\n') + '\n')
} catch (e) {
  check('the run', false, String(e))
} finally {
  child.kill()
  await sleep(500)
  // WebView2's own programs can hold the folder a little longer, on a busy computer above all:
  // one left behind among the temporary files is no failure.
  try {
    rmSync(work, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 })
  } catch {
    console.log(`(left behind: ${work})`)
  }
}
console.log(failures === 0 ? 'All checks passed.' : `${failures} checks failed.`)
process.exit(failures === 0 ? 0 : 1)

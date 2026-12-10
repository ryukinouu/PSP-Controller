import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  downscalingNote,
  choiceLabel,
  connectionHint,
  connectionLabel,
  gameLabel,
  keyFromEvent,
  keyLabel,
  modelName,
  padNote,
  pspColour,
  pspToRgba,
  stickModeLabel,
  stickMoves,
  stickVector,
  windowLabel,
} from './format.ts'
import type { KeyName, Profile, Status } from './types.ts'

const keys: KeyName[] = [
  { code: 'Space', label: 'Space', group: 'key' },
  { code: 'KeyW', label: 'W', group: 'key' },
  { code: 'Escape', label: 'Esc', group: 'key' },
  { code: 'WheelUp', label: 'Wheel up', group: 'mouse' },
  { code: 'PadA', label: 'Pad A', group: 'pad' },
]

test('keys are named for people and only known keys are taken', () => {
  assert.equal(keyLabel('KeyW', keys), 'W')
  assert.equal(keyLabel('', keys), 'Nothing')
  assert.equal(keyLabel('F13', keys), 'F13')
  assert.equal(keyFromEvent({ code: 'Escape' }, keys), 'Escape')
  assert.equal(keyFromEvent({ code: 'MetaLeft' }, keys), null)
  assert.equal(keyLabel('PadA', keys), 'Pad A')
  assert.equal(keyLabel('WheelUp', keys), 'Wheel up')
})

test('the PSP model and the connection read well', () => {
  assert.equal(modelName(2), 'PSP-3000')
  assert.equal(modelName(4), 'PSP Go')
  const status = { connection: 'connected', psp: { model: 2 }, message: '' } as unknown as Status
  assert.equal(connectionLabel(status), 'PSP-3000 connected')
  const searching = { connection: 'searching', psp: null, message: '' } as unknown as Status
  assert.match(connectionHint(searching), /Start PSP-Controller on the PSP/)
  const refused = { connection: 'refused', psp: null, message: 'PSP-Projector is running.' } as unknown as Status
  assert.equal(connectionHint(refused), 'PSP-Projector is running.')
})

test('the picture source and the games are described', () => {
  assert.equal(choiceLabel(null), 'No picture chosen')
  assert.equal(choiceLabel({ kind: 'window', program: 'x.exe', title: 'Hollow' }), 'Hollow')
  assert.equal(choiceLabel({ kind: 'test' }), 'Test picture')
  assert.equal(choiceLabel({ kind: 'screen' }), 'The whole screen')
  const w = { id: 1, title: 'Hollow', program: 'Hollow.exe', folder: 'Hollow', pid: 4, width: 1920, height: 1080, minimized: false }
  assert.equal(windowLabel(w), 'Hollow')
  assert.equal(windowLabel({ ...w, title: 'Untitled - Notepad', program: 'notepad.exe' }), 'Untitled - Notepad')
  assert.equal(windowLabel({ ...w, title: 'Lantern Keep', program: 'Game.exe' }), 'Lantern Keep (Game)')
  assert.equal(gameLabel({ program: 'Hollow.exe', folder: 'Hollow' }), 'Hollow.exe')
  assert.equal(gameLabel({ program: 'Game.exe', folder: 'Lantern Keep' }), 'Lantern Keep (Game.exe)')
  assert.equal(gameLabel({ program: 'Game.exe', folder: '' }), 'Game.exe')
})

test('the stick and the virtual controller are described', () => {
  assert.equal(stickModeLabel('padRight'), 'Right stick')
  const pad = { stick: 'padLeft', selectStick: 'padRight' } as Profile
  assert.ok(stickMoves(pad, 'padRight') && stickMoves(pad, 'padLeft') && !stickMoves(pad, 'mouse'))
  const status = (pad: string, padMessage = '') => ({ pad, padMessage }) as unknown as Status
  assert.equal(padNote(status('unused')).text, '')
  const missing = padNote(status('missing'))
  assert.equal(missing.tone, 'warn')
  assert.match(missing.text, /ViGEmBus 1\.22\.0/)
  assert.match(missing.text, /Install ViGEmBus downloads/) // the button beside the text
  assert.match(missing.text, /say yes to Windows/)
  assert.deepEqual(padNote(status('error', 'It broke.')), { text: 'It broke.', tone: 'warn' })
  assert.equal(padNote(status('on')).tone, 'info')
})

test('Downscaling says what it does, or that it is Pro and what is used meanwhile', () => {
  const pro = (standing: 'none' | 'on' | 'expired' | 'unconfirmed', downscaling = false) => ({ standing, downscaling })
  // Nothing to say while another filter is chosen.
  assert.deepEqual(downscalingNote('area', pro('none')), { text: '', tone: 'info', about: false })
  assert.equal(downscalingNote('nearest', pro('on', true)).text, '')
  // Unlocked.
  const on = downscalingNote('downscaling', pro('on', true))
  assert.equal(on.tone, 'info')
  assert.match(on.text, /lettering and outlines are sharpened/)
  assert.match(on.text, /supporting the project/)
  // Locked, each way, always saying what the picture uses instead.
  for (const [standing, words] of [
    ['none', /Supporters switch it on in Raven Suite/],
    ['expired', /paused/],
    ['unconfirmed', /could not be confirmed/],
    ['on', /renews it by itself within three days/],
  ] as const) {
    const note = downscalingNote('downscaling', pro(standing))
    assert.equal(note.tone, 'warn', standing)
    assert.match(note.text, /^Downscaling is part of Raven Suite Pro, the thank-you for people who support the project\./, standing)
    assert.match(note.text, words, standing)
    assert.match(note.text, /Until then the picture is made smaller with Sharp \(area\)\.$/, standing)
    assert.equal(note.about, standing === 'none', standing)
  }
  // A status from before Pro was known: locked, as without Pro.
  assert.equal(downscalingNote('downscaling', undefined).about, true)
})

test('the stick and the pixels convert', () => {
  assert.deepEqual(stickVector(128, 128), [0, 0])
  assert.deepEqual(stickVector(255, 1), [1, -1])
  // The PSP's own layout: red in the low five bits, blue in the high five.
  assert.equal(pspColour(255, 0, 0), 0x001f)
  assert.equal(pspColour(0, 255, 0), 0x07e0)
  assert.equal(pspColour(0, 0, 255), 0xf800)
  const src = new Uint16Array([0xffff, 0x001f, 0x07e0, 0xf800, 0x0000, pspColour(0xf4, 0x72, 0xb6)]).buffer
  const out = new Uint8ClampedArray(6 * 4)
  pspToRgba(src, out)
  assert.deepEqual([...out.slice(0, 4)], [255, 255, 255, 255])
  assert.deepEqual([...out.slice(4, 8)], [255, 0, 0, 255])
  assert.deepEqual([...out.slice(8, 12)], [0, 255, 0, 255])
  assert.deepEqual([...out.slice(12, 16)], [0, 0, 255, 255])
  assert.deepEqual([...out.slice(16, 20)], [0, 0, 0, 255])
  assert.deepEqual([...out.slice(20, 24)], [0xf7, 0x71, 0xb5, 255]) // pink stays pink
})

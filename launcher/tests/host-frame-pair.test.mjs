import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'
import { Script } from 'node:vm'

// Exercise the actual log handler without starting Tauri or loading the UI.
const main = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8')
const handler = main.match(/^function ingestLogMetrics\([\s\S]*?^}/m)
assert.ok(handler)
const script = new Script(stripTypeScriptTypes(handler[0]))

function ingest(text, process = { active: true, kind: 'play' }) {
  const telemetry = { startedAt: 1, fps: 24, frameMs: 41.7 }
  let hero = 0, chip = 0
  const scope = {
    process, telemetry,
    updateHeroLiveReadout() { hero++ },
    updateTopbarLiveChip() { chip++ },
  }
  script.runInNewContext(scope)
  scope.ingestLogMetrics({ source: 'stderr', text })
  return [telemetry.fps, telemetry.frameMs, hero, chip]
}

const unchanged = [24, 41.7, 0, 0]
const pair = '60.0 fps, 16.7 ms/frame (13.1 ms preparing), 4000 draws/frame'

test('bare and sourced host pairs refresh both readings together', () => {
  for (const prefix of ['', 'host: ', 'INFO larp_gpu::host: ']) {
    assert.deepEqual(ingest(prefix + pair), [60, 16.7, 1, 1])
  }
  assert.deepEqual(ingest('host: 0.2 fps, 5050.0 ms/frame'), [0.2, 5050, 1, 1])
})

test('caps, incomplete measurements and unrelated log messages are not samples', () => {
  for (const line of [
    'LARP_PACE_FPS: expected 5 to 120 fps; pacing off', 'cap 90 fps', 'cap ' + pair,
    'larp_gpu::host: 40 fps', 'XeSS frame generation: ' + pair,
    'times between presents over 100 frames: median 50.0; total interval 5000000 us',
  ]) assert.deepEqual(ingest(line), unchanged, line)
})

test('a non-finite value cannot leave a mixed pair', () => {
  const huge = '9'.repeat(320)
  assert.deepEqual(ingest(huge + ' fps, 12 ms/frame'), unchanged)
  assert.deepEqual(ingest('30 fps, ' + huge + ' ms/frame'), unchanged)
})

test('only active Play processes update live readings', () => {
  for (const status of [
    null, { active: false, kind: 'play' }, { active: true, kind: 'profile' }, { active: true, kind: 'shaders' },
  ]) {
    assert.deepEqual(ingest(pair, status), unchanged)
  }
})

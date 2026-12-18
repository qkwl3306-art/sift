// Local UI benchmark for an archived baseline and the current app. The only
// permitted input is the Rust page() output for our 60,000-file synthetic corpus.
import { build, preview } from 'vite'
import { chromium } from 'playwright-core'
import { resolve } from 'node:path'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import assert from 'node:assert/strict'
const baseline = resolve('qa-output/baseline-source-bench')
const qa = resolve('qa-output')
const exe =
  process.env.TEST_BROWSER ??
  [
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    '/usr/bin/chromium',
  ].find(existsSync)
assert.ok(exe, 'Set TEST_BROWSER to an installed Chromium-based browser.')
assert.ok(
  existsSync(resolve(baseline, 'src/App.tsx')),
  'Extract the known baseline into qa-output/baseline-source-bench.',
)
function read(name, n) {
  const file = resolve(qa, name)
  const json = readFileSync(file, 'utf8').replace(/^\uFEFF/, '')
  const v = JSON.parse(json)
  assert.deepEqual(
    [v.files, v.bytes, v.count, v.directoryId, v.offset, v.rows.length, v.pageSize],
    [60000, 119884800, 400, 0, 0, n, n],
  )
  assert.match(v.path, /Fangcun-benchmark-[0-9a-f]{32}$/i)
  assert.ok(v.rows.every((x) => /^batch-\d+$/.test(x.name)))
  return v
}
const before = read('render-before.json', 100)
const after = read('render-after.json', 150)
assert.deepEqual(
  before.rows.map(({ name, bytes }) => [name, bytes]),
  after.rows.slice(0, 100).map(({ name, bytes }) => [name, bytes]),
)
const matched = { ...after, pageSize: 100, rows: after.rows.slice(0, 100) }
const variants = { before, matched, after }
const servers = []
const raw = []
const med = (a) => {
  const s = [...a].sort((a, b) => a - b),
    i = Math.floor(a.length / 2)
  return (s[i] + s[Math.floor((s.length - 1) / 2)]) / 2
}
const percentile = (arr, p) => [...arr].sort((a, b) => a - b)[Math.ceil(arr.length * p) - 1]
const round = (x) => Math.round(x * 100) / 100
const setup = async (optimized) => {
  const root = optimized ? process.cwd() : baseline
  const outDir = resolve(qa, 'render-' + (optimized ? 'current' : 'baseline'))
  const options = {
    root,
    mode: 'production',
    logLevel: 'error',
    build: { outDir, emptyOutDir: false },
    resolve: { alias: [{ find: /^\.\/api$/, replacement: resolve('tests/render-wire.mjs') }] },
    define: { __OPTIMIZED_SURFACE__: JSON.stringify(optimized) },
  }
  await build(options)
  const server = await preview({
    root,
    build: { outDir },
    preview: { host: '127.0.0.1', port: 0, strictPort: false },
    logLevel: 'error',
  })
  servers.push(server)
  return 'http://127.0.0.1:' + server.httpServer.address().port
}
const viewport = { width: 1216, height: 800 }
const errors = []
let browser
async function one(name, origin, block) {
  const page = await browser.newPage({ viewport, colorScheme: 'light', reducedMotion: 'reduce' })
  page.on('pageerror', (e) => errors.push(e.message))
  await page.route('**/*', (route) =>
    route
      .request()
      .url()
      .startsWith(origin + '/')
      ? route.continue()
      : route.abort(),
  )
  await page.addInitScript((data) => {
    window.__rootPayload = data
  }, variants[name])
  await page.goto(origin)
  await page.getByRole('button', { name: /扫描 基准卷/ }).waitFor({ timeout: 5000 })
  for (let repeat = 0; repeat < 4; repeat++) {
    const timed = await page.evaluate(
      async ({ pause }) => {
        const until = async (predicate) => {
          const deadline = performance.now() + 6000
          while (!predicate()) {
            if (performance.now() > deadline) throw new Error('UI readiness timeout')
            await new Promise((r) => requestAnimationFrame(r))
          }
        }
        document.querySelector('button[aria-label="磁盘概览"]')?.click()
        await until(() => document.querySelector('button.drive:not(:disabled)'))
        document.querySelector('button.drive').click()
        await until(() => window.__finishFixture && document.querySelector('.scan-panel'))
        await new Promise((r) => requestAnimationFrame(r))
        await new Promise((r) => setTimeout(r, pause))
        const finish = window.__finishFixture
        window.__finishFixture = undefined
        return await new Promise((resolve, reject) => {
          const timeout = setTimeout(() => reject(new Error('no result tiles')), 5000)
          let t0 = 0
          const observer = new MutationObserver(() => {
            if (!document.querySelector('.results .treemap .tile rect')) return
            const tCommit = performance.now()
            observer.disconnect()
            requestAnimationFrame(() => {
              const t1 = performance.now()
              requestAnimationFrame(() => {
                const t2 = performance.now()
                clearTimeout(timeout)
                resolve({
                  commitMs: tCommit - t0,
                  nextFrameMs: t1 - t0,
                  followingFrameMs: t2 - t0,
                  rows: document.querySelectorAll('.rank-row').length,
                  tiles: document.querySelectorAll('.treemap .tile').length,
                })
              })
            })
          })
          observer.observe(document.body, { childList: true, subtree: true })
          t0 = performance.now()
          finish(window.__rootPayload)
        })
      },
      { pause: [0, 9, 4, 13, 2, 6, 11][(block + repeat * 2) % 7] },
    )
    assert.ok(timed.tiles > 0 && timed.tiles <= 151)
    assert.ok(name === 'before' ? timed.rows === 100 : timed.rows <= 26)
    raw.push({ name, block, repeat, ...timed })
  }
  await page.close()
}
try {
  const oldUrl = await setup(false)
  const newUrl = await setup(true)
  browser = await chromium.launch({ headless: true, executablePath: exe })
  // Rotate the order per block. The same offsets are used for all variants,
  // avoiding a biased 60 Hz timing sample from always resolving inside rAF.
  const labels = Object.keys(variants)
  for (let i = 0; i < 7; i++) {
    for (let j = 0; j < 3; j++) {
      const name = labels[(i + j) % labels.length]
      await one(name, name === 'before' ? oldUrl : newUrl, i)
    }
  }
  assert.deepEqual(errors, [])
  const summary = []
  for (const name of labels)
    for (const cold of [true, false]) {
      const samples = raw.filter((s) => s.name === name && (s.repeat === 0) === cold)
      const item = {
        variant: name,
        phase: cold ? 'fresh page' : 'same page',
        samples: samples.length,
        rows: med(samples.map((x) => x.rows)),
        tiles: med(samples.map((x) => x.tiles)),
      }
      for (const field of ['commitMs', 'nextFrameMs', 'followingFrameMs']) {
        item[field] = round(med(samples.map((s) => s[field])))
        item[field + 'P90'] = round(
          percentile(
            samples.map((s) => s[field]),
            0.9,
          ),
        )
      }
      summary.push(item)
    }
  console.table(summary)
  writeFileSync(
    resolve(qa, 'render-metrics.json'),
    JSON.stringify(
      {
        recorded: new Date().toISOString(),
        engine: browser.version(),
        viewport,
        method:
          'Actual bounded Rust page JSON, Vite release components, isolated headless Chromium; no Tauri IPC/webview/GPU presentation guarantee. t0 resolves fixture Promise; commit=first result SVG tile mutation; nextFrame=next rAF, followingFrame=second rAF. Older 100 and newer 150 + matched 100. Seven fresh pages per variant and three repeats per page; median/P90 ms.',
        summary,
        raw,
      },
      null,
      2,
    ),
  )
} finally {
  await browser?.close()
  for (const server of servers) await server.close()
}

// Windows-only self-test for the freshly built Fangcun executable.
// No input injection, file pickers, drive scans, recycle operations, or existing browser sessions.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createServer } from 'node:net'
import { createHash } from 'node:crypto'
import { mkdir, mkdtemp, readFile, realpath, stat, writeFile } from 'node:fs/promises'
import { resolve, join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { chromium } from 'playwright-core'

assert.equal(process.platform, 'win32')
const exe = resolve('src-tauri', 'target', 'release', 'disk-cleaner.exe')
assert.equal((await realpath(exe)).toLowerCase(), exe.toLowerCase())
const size = (await stat(exe)).size
const sha256 = createHash('sha256')
  .update(await readFile(exe))
  .digest('hex')
if (process.argv[2]) assert.equal(sha256, process.argv[2].toLowerCase(), 'Unexpected build artifact')
const output = resolve('qa-output')
await mkdir(output, { recursive: true })
const profile = await mkdtemp(join(output, 'test-webview-'))
// Use a fresh kernel-assigned loopback port. WebView2 does not consistently publish DevToolsActivePort.
const reservation = createServer()
await new Promise((resolve, reject) => reservation.once('error', reject).listen(0, '127.0.0.1', resolve))
const port = reservation.address().port
const ownUrl = 'http://127.0.0.1:' + port
await new Promise((resolve) => reservation.close(resolve))
const app = spawn(exe, [], {
  cwd: output,
  windowsHide: true,
  stdio: 'ignore',
  env: {
    ...process.env,
    WEBVIEW2_USER_DATA_FOLDER: profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
      '--remote-debugging-port=' +
      port +
      ' --remote-debugging-address=127.0.0.1 --disable-background-networking --no-first-run',
  },
})
let browser
let diagnostics = 'no private profile yet'
const until = Date.now() + 12500
const ensureApp = () => {
  assert.equal(app.exitCode, null, 'Fangcun exited early: ' + app.exitCode)
  assert.ok(Date.now() < until, 'Isolated Fangcun WebView2 unavailable: ' + diagnostics)
}
async function ownEndpoint() {
  for (;;) {
    ensureApp()
    const ownProfile = await stat(join(profile, 'EBWebView')).catch(() => null)
    if (ownProfile?.isDirectory()) {
      const targets = await fetch(ownUrl + '/json/list', {
        redirect: 'error',
        signal: AbortSignal.timeout(720),
      })
        .then((response) => {
          diagnostics = 'private HTTP ' + response.status
          return response.json()
        })
        .catch((e) => {
          diagnostics = 'private profile created, HTTP result ' + (e.cause?.code ?? e.name)
          return null
        })
      if (Array.isArray(targets)) {
        const pages = targets.filter((t) => t.type === 'page' || t.type === 'webview')
        const expected = pages.filter((p) => p.url.startsWith('https://tauri.localhost/'))
        diagnostics = JSON.stringify({
          targets: targets.length,
          pages: pages.length,
          expected: expected.length,
          blank: targets.filter((t) => t.url === 'about:blank').length,
          appTitle: targets.filter((t) => t.title?.includes('Sift')).length,
          nonHttpsTauri: targets.filter((t) => t.url?.startsWith('http://tauri.localhost')).length,
        })
        if (pages.length === 1 && expected.length === 1) {
          ensureApp()
          return ownUrl
        }
      }
    }
    await wait(150)
  }
}

try {
  browser = await chromium.connectOverCDP(await ownEndpoint(), { timeout: 8000 })
  const windowsPages = () =>
    browser
      .contexts()
      .flatMap((c) => c.pages())
      .filter((p) => p.url().startsWith('https://tauri.localhost/'))
  while (windowsPages().length === 0) {
    ensureApp()
    await wait(150)
  }
  assert.equal(windowsPages().length, 1)
  const page = windowsPages()[0]
  page.setDefaultTimeout(6500)
  const errors = []
  page.on('pageerror', (err) => errors.push(err.message))
  await page.getByRole('heading', { name: '磁盘概览' }).waitFor()
  assert.ok((await page.title()).includes('Sift'))
  const disks = page.getByRole('button', { name: /^扫描 / })
  await disks.first().waitFor()
  const count = await disks.count()
  assert.ok(count > 0)
  assert.ok(await page.getByRole('button', { name: '选择文件夹' }).isEnabled())
  const refresh = page.getByRole('button', { name: '刷新' })
  await refresh.click()
  await disks.first().waitFor()
  assert.equal(await disks.count(), count)
  const theme = page.getByRole('button', { name: /切换(浅|深)色模式/ })
  const before = await theme.getAttribute('aria-label')
  await theme.click()
  assert.notEqual(await theme.getAttribute('aria-label'), before)
  await theme.click()
  assert.equal(await theme.getAttribute('aria-label'), before)
  assert.equal(await page.getByRole('alert').count(), 0, 'Desktop reported an error')
  assert.deepEqual(errors, [])
  const report = {
    time: new Date().toISOString(),
    sha256,
    size,
    window: 'main',
    realDiskCards: count,
    refreshed: true,
    themeRoundTrip: true,
    scanned: false,
    recycled: false,
  }
  await writeFile(join(output, 'native-smoke.json'), JSON.stringify(report, null, 2))
  console.log(JSON.stringify(report))
} finally {
  try {
    await browser?.close()
  } finally {
    if (app.exitCode === null && !app.killed) app.kill()
  }
}

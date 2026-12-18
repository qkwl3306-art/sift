// Render the app in a disposable browser with a synthetic backend, never a real disk.
import { build, preview } from 'vite'
import { chromium } from 'playwright-core'
import { resolve } from 'node:path'
import { existsSync } from 'node:fs'
import assert from 'node:assert/strict'
const outDir = resolve('qa-output/preview')
const browserPath =
  process.env.TEST_BROWSER ??
  [
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    '/usr/bin/chromium',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  ].find((p) => existsSync(p))
assert.ok(browserPath, 'Set TEST_BROWSER to a local Chromium executable.')
await build({
  mode: 'test',
  logLevel: 'warn',
  resolve: { alias: [{ find: /^\.\.?\/api$/, replacement: resolve('tests/fixture.ts') }] },
  build: { outDir },
})
const server = await preview({
  build: { outDir },
  preview: { host: '127.0.0.1', port: 0, strictPort: false },
  logLevel: 'warn',
})
let browser
try {
  browser = await chromium.launch({ headless: true, executablePath: browserPath })
  const port = server.httpServer.address().port
  const origin = 'http://127.0.0.1:' + port
  const errors = []
  for (const [width, height, colorScheme] of [
    [1216, 800, 'light'],
    [940, 680, 'dark'],
  ]) {
    const page = await browser.newPage({
      viewport: { width, height },
      colorScheme,
      reducedMotion: 'reduce',
    })
    page.on('pageerror', (e) => errors.push(e.message))
    await page.route('**/*', (route) =>
      route
        .request()
        .url()
        .startsWith(origin + '/')
        ? route.continue()
        : route.abort(),
    )
    await page.goto(origin)
    const snap = async (name) => {
      const overflow = await page
        .locator('body')
        .evaluate((el) => el.scrollWidth > innerWidth + 1 || el.scrollHeight > innerHeight + 1)
      assert.equal(overflow, false, 'unexpected page overflow: ' + name)
      await page.screenshot({ path: 'qa-output/' + name + '-' + colorScheme + '.png' })
    }
    const start = page.getByRole('button', { name: /扫描 系统/ })
    await start.waitFor({ timeout: 5000 })
    await snap('home')
    await start.click()
    await page.getByRole('img', { name: /扫描中顶层空间分布预览/ }).waitFor({ timeout: 5000 })
    assert.equal(await page.getByRole('button', { name: '移入回收站' }).count(), 0)
    await snap('scan')
    const project = page.getByRole('button', { name: '进入 开发项目' })
    await project.waitFor({ timeout: 5000 })
    await page.mouse.move(12, 12)
    await snap('results')
    const diagnostics = page.getByRole('button', { name: '扫描诊断' })
    const timing = page.getByRole('region', { name: '扫描诊断明细' })
    assert.equal(await timing.isVisible(), false)
    await diagnostics.hover()
    await timing.waitFor({ timeout: 5000 })
    const foot = await page.locator('.map-foot').boundingBox()
    const card = await timing.boundingBox()
    assert.ok(foot && card && card.y >= 0 && card.y < foot.y, 'diagnostic card opens upward')
    assert.ok(
      card.x >= foot.x && card.x + card.width <= foot.x + foot.width,
      'card stays in the treemap',
    )
    await snap('diagnostics')
    await diagnostics.focus()
    await page.keyboard.press('Escape')
    assert.equal(await timing.isVisible(), false)
    await diagnostics.click()
    await timing.waitFor({ timeout: 5000 })
    await page.mouse.move(12, 12)
    assert.ok(await timing.isVisible(), 'click keeps diagnostics open for touch/read')
    await page.keyboard.press('Escape')
    assert.equal(await timing.isVisible(), false)

    assert.ok((await page.locator('.rank-row').count()) < 30)
    await page.locator('.rank-scroll').evaluate((el) => {
      el.scrollTop = el.scrollHeight
    })
    await page.locator('.rank-row[aria-posinset="150"]').waitFor({ timeout: 5000 })
    await page.locator('.rank-scroll').evaluate((el) => {
      el.scrollTop = 0
    })
    await page.locator('.rank-row[aria-posinset="1"]').waitFor({ timeout: 5000 })
    await project.hover()
    assert.ok(await page.getByRole('tooltip').isVisible())
    await project.click()
    await page.getByText('此文件夹为空').waitFor({ timeout: 5000 })
    await page.keyboard.press('Backspace')
    await page.getByRole('list').getByText('Windows', { exact: true }).click()
    assert.ok(await page.getByRole('button', { name: '移入回收站' }).isDisabled())
    await page.getByRole('button', { name: '下一页' }).click()
    await page.getByText('151–190 / 190').waitFor({ timeout: 5000 })
    await page.getByRole('button', { name: '上一页' }).click()
    await page.getByRole('list').getByText('开发项目', { exact: true }).click()
    assert.ok(await page.getByRole('button', { name: '移入回收站' }).isEnabled())
    await snap('selected')
    await page.getByRole('button', { name: '建议可删', exact: true }).click()
    await page.getByText('本页命中 1 项').waitFor()
    await page.getByRole('button', { name: '全部', exact: true }).click()
    await page.getByRole('button', { name: 'AI 设置' }).click()
    await page.getByRole('dialog', { name: 'AI 设置' }).waitFor()
    await snap('advice-settings')
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: '大文件雷达' }).click()
    await page.getByText('fixture-large.zip', { exact: true }).waitFor()
    await page.getByLabel('文件分类').selectOption('archive')
    await page.getByLabel('大小门槛').selectOption('500000000')
    await page.getByText('fixture-large.zip', { exact: true }).waitFor()
    await snap('radar')
    await page.getByRole('button', { name: '查看用途：fixture-large.zip' }).click()
    const advice = page.getByRole('region', { name: '选中文件用途' })
    await advice.getByRole('button', { name: 'AI 识别用途' }).click()
    const consent = page.getByRole('dialog', { name: 'AI 识别用途' })
    await consent.waitFor()
    await snap('advice-consent')
    await consent.getByRole('button', { name: '确认发送并识别' }).click()
    await advice.getByText('模拟识别结果', { exact: true }).waitFor()
    await snap('radar-advice')
    await page.getByRole('button', { name: '安全清理' }).click()
    await page.getByRole('button', { name: '扫描临时文件' }).click()
    await page.getByRole('checkbox', { name: '选择 dry-run.tmp' }).check()
    await snap('cleanup')
    await page.getByRole('button', { name: '移入回收站', exact: true }).click()
    await page.getByRole('alertdialog').waitFor()
    await snap('cleanup-confirm')
    await page.getByRole('button', { name: '取消' }).click()
    await page.getByRole('button', { name: '清空回收站' }).click()
    await page.getByRole('button', { name: '继续，交给 Windows 确认' }).waitFor()
    await snap('bin-confirm')
    await page.getByRole('button', { name: '取消' }).click()
    await page.close()
    console.log('OK: ' + colorScheme + ' ' + width + 'x' + height)
  }
  assert.deepEqual(errors, [])
} finally {
  await browser?.close()
  await server.close()
}

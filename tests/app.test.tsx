// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { api, type Directory, type Item, type Progress } from '../src/api'
import App from '../src/App'

vi.mock('../src/api', () => ({
  api: {
    native: true,
    disks: vi.fn(),
    restart: vi.fn(),
    pick: vi.fn(),
    progress: vi.fn(),
    scan: vi.fn(),
    cancel: vi.fn(),
    close: vi.fn(),
    page: vi.fn(),
    reveal: vi.fn(),
    recycle: vi.fn(),
    radar: vi.fn(),
    junkScan: vi.fn(),
    junkRecycle: vi.fn(),
    binStats: vi.fn(),
    binOpen: vi.fn(),
    binEmpty: vi.fn(),
    aiConfig: vi.fn(),
    aiSave: vi.fn(),
    aiClear: vi.fn(),
    aiTest: vi.fn(),
    aiIdentify: vi.fn(),
  },
}))
const f = (
  id: number,
  name: string,
  dir: boolean,
  bytes: number,
  reason: string | null = null,
): Item => ({ id, name, path: 'T:\\' + name, dir, bytes, files: 1, protected: reason, skipped: 0 })
const example: Directory = {
  runId: 'demo-run',
  directoryId: 0,
  path: 'T:\\',
  crumbs: [{ id: 0, name: 'T:\\' }],
  elapsedMs: 1000,
  files: 3,
  bytes: 111000,
  skipped: 1,
  count: 3,
  offset: 0,
  pageSize: 100,
  rows: [
    f(3, 'Windows', true, 70000, '系统或应用数据受保护'),
    f(2, 'projects', true, 39000),
    f(1, 'note.txt', false, 2000),
  ],
  tiles: [],
}
let notify: (data: Progress) => void
beforeEach(() => {
  vi.clearAllMocks()
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    },
  )
  vi.mocked(api.disks).mockResolvedValue([
    {
      name: '测试盘',
      mount: 'T:\\',
      id: 'disk-id',
      total: 1000000,
      available: 850000,
      filesystem: 'NTFS',
      removable: false,
    },
  ])
  vi.mocked(api.scan).mockResolvedValue(example)
  vi.mocked(api.progress).mockImplementation(async (cb) => {
    notify = cb
    return () => {}
  })
  vi.mocked(api.pick).mockResolvedValue(null)
  vi.mocked(api.aiConfig).mockResolvedValue(null)
  vi.mocked(api.page).mockResolvedValue(example)
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

async function start() {
  render(<App />)
  fireEvent.click(await screen.findByRole('button', { name: /扫描.*测试盘/ }))
  return await screen.findByRole('list', { name: '大小排行' })
}

describe('Desktop actions', () => {
  it('only requests a disk by its capability, disables recycle for protected folders', async () => {
    const list = await start()
    expect(api.scan).toHaveBeenCalledWith('disk-id', expect.any(String))
    fireEvent.click(within(list).getByText('Windows'))
    expect((screen.getByRole('button', { name: '移入回收站' }) as HTMLButtonElement).disabled).toBe(true)
    expect(screen.getByText('系统或应用数据受保护')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: '在资源管理器中定位' }))
    await waitFor(() => expect(api.reveal).toHaveBeenCalledWith('demo-run', 3))
    expect(api.recycle).not.toHaveBeenCalled()
  })
  it('synchronizes map/list and drills into a folder on the same snapshot', async () => {
    const list = await start()
    vi.mocked(api.page).mockResolvedValueOnce({
      ...example,
      directoryId: 2,
      path: 'T:\\projects',
      crumbs: [...example.crumbs, { id: 2, name: 'projects' }],
      count: 0,
      bytes: 0,
      files: 0,
      rows: [],
      skipped: 0,
    })
    const rect = screen.getByRole('button', { name: '进入 projects' })
    fireEvent.mouseEnter(rect)
    expect(within(list).getByText('projects').closest('li')?.dataset.active).toBe('true')
    fireEvent.click(rect)
    await waitFor(() => expect(api.page).toHaveBeenCalledWith('demo-run', 2, 0))
    expect(await screen.findByText('此文件夹为空')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: 'T:\\' }))
    expect(await screen.findByText('大小排行')).toBeTruthy()
    expect(api.scan).toHaveBeenCalledTimes(1)
  })
  it('refreshes one page only after confirmed recycle; cancel keeps entries intact', async () => {
    await start()
    vi.mocked(api.recycle).mockResolvedValueOnce(false).mockResolvedValueOnce(true)
    vi.mocked(api.page).mockResolvedValueOnce({
      ...example,
      count: 2,
      files: 2,
      rows: example.rows.slice(0, 2),
      bytes: 109000,
    })
    fireEvent.click(within(screen.getByRole('list')).getByText('note.txt'))
    const button = screen.getByRole('button', { name: '移入回收站' })
    fireEvent.click(button)
    await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false))
    expect(api.page).not.toHaveBeenCalled()
    expect(api.recycle).toHaveBeenCalledWith('demo-run', 1)
    fireEvent.click(button)
    await waitFor(() => expect(within(screen.getByRole('list')).queryByText('note.txt')).toBeNull())
    expect(api.page).toHaveBeenCalledTimes(1)
    expect(api.scan).toHaveBeenCalledTimes(1)
    expect(screen.getByText(/回收站仍占用磁盘空间/)).toBeTruthy()
  })
  it('keeps the row and shows the native error on failed recycle', async () => {
    const list = await start()
    vi.mocked(api.recycle).mockRejectedValueOnce('回收被拒绝')
    fireEvent.click(within(list).getByText('note.txt'))
    fireEvent.click(screen.getByRole('button', { name: '移入回收站' }))
    expect(await screen.findByText('回收被拒绝')).toBeTruthy()
    expect(within(list).getByText('note.txt')).toBeTruthy()
    expect(api.page).not.toHaveBeenCalled()
  })
  it('drops the current native snapshot when returning to disk selection', async () => {
    await start()
    fireEvent.click(screen.getByRole('button', { name: '磁盘概览' }))
    expect(await screen.findByRole('button', { name: /扫描.*测试盘/ })).toBeTruthy()
    expect(api.close).toHaveBeenCalledWith('demo-run')
    expect(api.scan).toHaveBeenCalledTimes(1)
  })
  it('uses a native folder-picker capability instead of the displayed directory path', async () => {
    vi.mocked(api.pick).mockResolvedValueOnce({ id: 'folder-token', mount: 'T:\\folder with spaces' })
    render(<App />)
    await screen.findByRole('button', { name: /扫描.*测试盘/ })
    fireEvent.click(screen.getByRole('button', { name: '选择文件夹' }))
    expect(await screen.findByText('大小排行')).toBeTruthy()
    expect(api.scan).toHaveBeenCalledWith('folder-token', expect.any(String))
  })
  it('when scan completion races cancellation, discards the finished snapshot', async () => {
    let finish!: (data: Directory) => void
    vi.mocked(api.scan).mockImplementationOnce(
      () =>
        new Promise<Directory>((resolve) => {
          finish = resolve
        }),
    )
    vi.mocked(api.cancel).mockImplementationOnce(async () => {
      finish(example)
    })
    render(<App />)
    fireEvent.click(await screen.findByRole('button', { name: /扫描.*测试盘/ }))
    await waitFor(() => expect(api.scan).toHaveBeenCalledTimes(1))
    fireEvent.click(screen.getByRole('button', { name: '取消扫描' }))
    expect(await screen.findByText('扫描已取消')).toBeTruthy()
    expect(api.close).toHaveBeenCalledWith('demo-run')
    expect(screen.queryByText('大小排行')).toBeNull()
  })
  it('ignores stale scan events, cancels by job ID, and never publishes a partial tree', async () => {
    let reject!: (e: string) => void
    vi.mocked(api.scan).mockImplementationOnce(
      () =>
        new Promise((_, r) => {
          reject = r
        }),
    )
    vi.mocked(api.cancel).mockImplementation(async () => {
      reject('CANCELLED')
    })
    render(<App />)
    fireEvent.click(await screen.findByRole('button', { name: /扫描.*测试盘/ }))
    await waitFor(() => expect(api.scan).toHaveBeenCalledTimes(1))
    const runId = vi.mocked(api.scan).mock.calls[0][1]
    const data: Progress = {
      runId,
      files: 5678,
      bytes: 1200,
      current: 'T:\\test',
      skipped: 2,
      organizing: false,
    }
    act(() => {
      notify({ ...data, runId: 'old', current: 'old-path' })
      notify(data)
    })
    expect(screen.queryByText('old-path')).toBeNull()
    expect(screen.getByText(data.current)).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: '取消扫描' }))
    expect(await screen.findByRole('button', { name: /扫描.*测试盘/ })).toBeTruthy()
    expect(api.cancel).toHaveBeenCalledWith(runId)
    expect(screen.queryByText('大小排行')).toBeNull()
  })
})

describe('Preview and elevation boundary', () => {
  it('only requests administrator restart via an explicit home-page click and survives UAC cancellation', async () => {
    vi.mocked(api.disks).mockResolvedValueOnce([
      {
        id: 'test',
        mount: 'X:\\',
        name: '本地',
        total: 10,
        available: 8,
        filesystem: 'NTFS',
        removable: false,
        elevated: false,
        fastCapable: true,
      },
    ])
    vi.mocked(api.restart).mockRejectedValueOnce('未重新启动。')
    render(<App />)
    const button = await screen.findByRole('button', { name: '以管理员重启开启极速秒扫' })
    expect(api.restart).not.toHaveBeenCalled()
    expect(api.scan).not.toHaveBeenCalled()
    fireEvent.click(button)
    await screen.findByRole('alert')
    expect(api.restart).toHaveBeenCalledTimes(1)
    expect(api.scan).not.toHaveBeenCalled()
    expect((button as HTMLButtonElement).disabled).toBe(false)
  })
  it.each([true, false])(
    'lets Shell confirm eligible elevated rows but protects ineligible rows (MFT=%s)',
    async (mft) => {
      vi.mocked(api.disks).mockResolvedValueOnce([
        {
          id: 'test',
          mount: 'T:\\',
          name: '测试盘',
          total: 20,
          available: 12,
          filesystem: 'NTFS',
          removable: false,
          elevated: true,
          fastCapable: true,
        },
      ])
      vi.mocked(api.scan).mockResolvedValueOnce({ ...example, mft, elevated: true, fallback: !mft })
      const list = await start()
      expect(screen.queryByRole('button', { name: '以管理员重启开启极速秒扫' })).toBeNull()
      const remove = screen.getByRole('button', { name: '移入回收站' }) as HTMLButtonElement
      fireEvent.click(within(list).getByText('Windows'))
      expect(remove.disabled).toBe(true)
      fireEvent.click(remove)
      expect(api.recycle).not.toHaveBeenCalled()
      fireEvent.click(within(list).getByText('note.txt'))
      expect(remove.disabled).toBe(false)
      vi.mocked(api.recycle).mockResolvedValueOnce(false)
      fireEvent.click(remove)
      await waitFor(() => expect(api.recycle).toHaveBeenCalledWith('demo-run', 1))
      expect(
        screen.getByText(mft ? /MFT 极速 · 系统文件保护中\s*· 逻辑大小/ : /已回退至多线程/),
      ).toBeTruthy()
    },
  )
  it('uses preview-only surfaces, keeps a map through lighter events and clears it on fallback', async () => {
    let finish!: (view: Directory) => void
    vi.mocked(api.scan).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve
        }),
    )
    render(<App />)
    fireEvent.click(await screen.findByRole('button', { name: /扫描.*测试盘/ }))
    await waitFor(() => expect(api.scan).toHaveBeenCalledTimes(1))
    const runId = vi.mocked(api.scan).mock.calls[0][1]
    const event = {
      runId,
      files: 20,
      bytes: 200,
      current: 'T:\\',
      organizing: false,
      skipped: 0,
      count: 400,
      mft: true,
    }
    const frame = {
      ...event,
      partial: [
        { id: 5, bytes: 120, name: '分支 A', dir: true },
        { id: 6, bytes: 30, name: '分支 B', dir: false },
      ],
    }
    act(() => notify({ ...frame, runId: 'stale' }))
    expect(screen.queryByRole('img')).toBeNull()
    act(() => notify(frame))
    const chart = screen.getByRole('img', { name: /顶层空间/ })
    expect(chart.querySelectorAll('rect')).toHaveLength(3)
    expect(screen.queryByRole('button', { name: '移入回收站' })).toBeNull()
    expect(screen.queryByRole('list')).toBeNull()
    act(() => notify({ ...event, bytes: 250 }))
    expect(screen.getByRole('img', { name: /顶层空间/ })).toBe(chart)
    act(() => notify({ ...event, mft: false }))
    expect(screen.queryByRole('img', { name: /顶层空间/ })).toBeNull()
    await act(async () => finish(example))
    expect(await screen.findByRole('list')).toBeTruthy()
    expect(api.page).not.toHaveBeenCalled()
  })
  it('keeps the ranking DOM at viewport scale while data and map stop at 150 entries', async () => {
    const rows = Array.from({ length: 150 }, (_, i) => f(1000 + i, 'rank-' + i, true, 50))
    vi.mocked(api.scan).mockResolvedValueOnce({
      ...example,
      pageSize: 150,
      files: 1000,
      count: 1000,
      bytes: 8000,
      rows,
    })
    const list = await start()
    expect(list.querySelectorAll('[data-row]').length).toBeLessThan(25)
    expect(document.querySelectorAll('svg.treemap .tile')).toHaveLength(151)
    fireEvent.mouseEnter(screen.getByRole('button', { name: '进入 rank-149' }))
    await waitFor(() =>
      expect(within(list).getByText('rank-149').closest('li')?.dataset.active).toBe('true'),
    )
    expect(list.querySelectorAll('[data-row]').length).toBeLessThan(25)
  })
})

describe('Scan diagnostics', () => {
  it('shows true MFT timing on hover and keyboard focus, does not confuse it with paint', async () => {
    const diagnostics = { index_read_ms: 412.457, tree_build_ms: 106, first_screen_ms: 0 }
    vi.mocked(api.scan).mockResolvedValueOnce({ ...example, mft: true, diagnostics })
    await start()
    const trigger = screen.getByRole('button', { name: '扫描诊断' })
    expect(screen.queryByRole('region', { name: '扫描诊断明细' })).toBeNull()
    fireEvent.mouseEnter(trigger)
    const pane = screen.getByRole('region', { name: '扫描诊断明细' })
    expect(within(pane).getByText('MFT 极速 · 系统文件保护中')).toBeTruthy()
    expect(within(pane).getByText('412.46 毫秒')).toBeTruthy()
    expect(within(pane).getByText('首屏数据生成')).toBeTruthy()
    expect(within(pane).getByText('< 0.01 毫秒')).toBeTruthy()
    fireEvent.mouseLeave(trigger)
    expect(screen.queryByRole('region', { name: '扫描诊断明细' })).toBeNull()
    fireEvent.focus(trigger)
    expect(screen.getByRole('region', { name: '扫描诊断明细' })).toBeTruthy()
    fireEvent.keyDown(trigger, { key: 'Escape' })
    expect(screen.queryByRole('region', { name: '扫描诊断明细' })).toBeNull()
  })
  it('shows a fallback reason with partial stage data and opens by click after blur', async () => {
    const diagnostics = {
      fallback_reason: '索引读取失败 (OS 5)',
      mft_attempt_ms: 124,
      tree_build_ms: null,
    }
    vi.mocked(api.scan).mockResolvedValueOnce({ ...example, fallback: true, diagnostics })
    await start()
    const trigger = screen.getByRole('button', { name: '扫描诊断' })
    fireEvent.click(trigger)
    fireEvent.blur(trigger)
    const pane = screen.getByRole('region', { name: '扫描诊断明细' })
    expect(within(pane).getByText('多线程扫描（MFT 回退）')).toBeTruthy()
    expect(within(pane).getByText('索引读取失败 (OS 5)')).toBeTruthy()
    expect(within(pane).getByText('124 毫秒')).toBeTruthy()
    expect(within(pane).getAllByText('未记录')).toHaveLength(3)
    fireEvent.click(trigger)
    expect(screen.queryByRole('region', { name: '扫描诊断明细' })).toBeNull()
  })
  it('does not invent a fallback or stage timings without metadata', async () => {
    await start()
    fireEvent.click(screen.getByRole('button', { name: '扫描诊断' }))
    const pane = screen.getByRole('region', { name: '扫描诊断明细' })
    expect(within(pane).getByText('普通多线程扫描')).toBeTruthy()
    expect(within(pane).queryByText('回退原因')).toBeNull()
    expect(within(pane).getAllByText('未记录')).toHaveLength(3)
  })
})

describe('Safe cleanup and large file radar', () => {
  it('honors genuine backend readonly and hides non-whitelisted candidates regardless of elevation', async () => {
    vi.mocked(api.junkScan).mockResolvedValue({
      scanId: 'readonly-cap',
      readonly: true,
      candidates: [
        { id: 7, name: 'cache.tmp', path: 'T:\\cache.tmp', kind: 'temp', bytes: 10, files: 1 },
        { id: 8, name: 'not-allowed', path: 'T:\\not-allowed', kind: 'unknown', bytes: 20, files: 1 },
      ],
    })
    vi.mocked(api.binStats).mockResolvedValue({ items: 2, bytes: 1024, readonly: true })
    render(<App />)
    await screen.findByRole('button', { name: /扫描.*测试盘/ })
    fireEvent.click(screen.getByRole('button', { name: '安全清理' }))
    fireEvent.click(screen.getByRole('button', { name: '扫描临时文件' }))
    expect(
      ((await screen.findByRole('checkbox', { name: '选择 cache.tmp' })) as HTMLInputElement).disabled,
    ).toBe(true)
    expect(screen.queryByRole('checkbox', { name: '选择 not-allowed' })).toBeNull()
    expect((screen.getByRole('button', { name: '清空回收站' }) as HTMLButtonElement).disabled).toBe(true)
    expect(api.junkRecycle).not.toHaveBeenCalled()
    expect(api.binEmpty).not.toHaveBeenCalled()
  })

  it('requires a fresh scan for radar and uses the completed run and strict decimal limit', async () => {
    vi.mocked(api.scan).mockResolvedValueOnce({ ...example, mft: true, elevated: true })
    vi.mocked(api.recycle).mockResolvedValueOnce(false)
    vi.mocked(api.radar).mockResolvedValue([
      {
        id: 91,
        name: 'archive.zip',
        path: 'T:\\archive.zip',
        kind: 'archive',
        bytes: 700000000,
        protected: null,
      },
    ])
    render(<App />)
    await screen.findByRole('button', { name: /扫描.*测试盘/ })
    fireEvent.click(screen.getByRole('button', { name: '大文件雷达' }))
    expect(screen.getByText(/先完成一次扫描/)).toBeTruthy()
    expect(api.radar).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button', { name: '磁盘分析' }))
    fireEvent.click(await screen.findByRole('button', { name: /扫描.*测试盘/ }))
    await screen.findByRole('list', { name: '大小排行' })
    fireEvent.click(screen.getByRole('button', { name: '大文件雷达' }))
    fireEvent.change(screen.getByLabelText('文件分类'), { target: { value: 'archive' } })
    fireEvent.change(screen.getByLabelText('大小门槛'), { target: { value: '500000000' } })
    await waitFor(() => expect(api.radar).toHaveBeenLastCalledWith('demo-run', 'archive', 500000000))
    fireEvent.click(await screen.findByRole('button', { name: '查看用途：archive.zip' }))
    const details = screen.getByRole('region', { name: '选中文件用途' })
    expect(within(details).getByText(/无法判断/)).toBeTruthy()
    fireEvent.click(within(details).getByRole('button', { name: 'AI 识别用途' }))
    const settings = await screen.findByRole('dialog', { name: 'AI 设置' })
    expect(within(settings).getByRole('button', { name: '本地 Ollama' })).toBeTruthy()
    expect((within(settings).getByRole('button', { name: '测试连接' }) as HTMLButtonElement).disabled).toBe(true)
    expect(api.aiIdentify).not.toHaveBeenCalled()
    expect(api.aiTest).not.toHaveBeenCalled()
    fireEvent.click(within(settings).getByRole('button', { name: '关闭弹窗' }))
    fireEvent.click(await screen.findByRole('button', { name: '移入回收站：archive.zip' }))
    await waitFor(() => expect(api.recycle).toHaveBeenCalledWith('demo-run', 91))
  })
  it('does not move unchecked candidates; batch needs a separate explicit confirmation', async () => {
    vi.mocked(api.junkScan).mockResolvedValue({
      scanId: 'cap',
      readonly: false,
      candidates: [
        { id: 1, name: 'a.tmp', path: 'T:\\a.tmp', kind: 'temp', bytes: 2048, modifiedMs: 0, files: 1 },
        { id: 2, name: 'b.tmp', path: 'T:\\b.tmp', kind: 'temp', bytes: 4096, modifiedMs: 0, files: 1 },
      ],
    })
    vi.mocked(api.binStats).mockResolvedValue({ items: 2, bytes: 1024, readonly: false })
    vi.mocked(api.junkRecycle).mockResolvedValue({ recycledIds: [1], recycledBytes: 2048, errors: [] })
    render(<App />)
    await screen.findByRole('button', { name: /扫描.*测试盘/ })
    fireEvent.click(screen.getByRole('button', { name: '安全清理' }))
    fireEvent.click(screen.getByRole('button', { name: '扫描临时文件' }))
    const box = (await screen.findByRole('checkbox', { name: '选择 a.tmp' })) as HTMLInputElement
    expect(box.checked).toBe(false)
    expect((screen.getByRole('button', { name: '移入回收站' }) as HTMLButtonElement).disabled).toBe(true)
    fireEvent.click(box)
    fireEvent.click(screen.getByRole('button', { name: '移入回收站' }))
    expect(api.junkRecycle).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button', { name: '确认移入回收站' }))
    await waitFor(() => expect(api.junkRecycle).toHaveBeenCalledWith('cap', [1]))
    expect(await screen.findByText(/不代表已释放磁盘空间/)).toBeTruthy()
    expect(screen.queryByRole('checkbox', { name: '选择 a.tmp' })).toBeNull()
    expect(screen.getByRole('checkbox', { name: '选择 b.tmp' })).toBeTruthy()
    expect(api.binEmpty).not.toHaveBeenCalled()
  })
})


describe('File advice and optional AI', () => {
  it('shows local badges and impacts and filters only the loaded page, without a request', async () => {
    const rows = example.rows.map((row) => ({
      ...row,
      advice: row.id === 1
        ? { level: 'safe' as const, source: 'rule' as const, purpose: '可重建测试缓存', impact: '下次运行会重建。' }
        : { level: 'keep' as const, source: 'rule' as const, purpose: '重要测试资料', impact: '删除后需要从备份恢复。' },
    }))
    vi.mocked(api.scan).mockResolvedValueOnce({ ...example, rows })
    const list = await start()
    fireEvent.click(screen.getByRole('button', { name: '建议可删' }))
    expect(within(list).getByText('可重建测试缓存')).toBeTruthy()
    expect(within(list).queryByText('Windows')).toBeNull()
    fireEvent.click(within(list).getByText('note.txt'))
    expect(screen.getByText(/下次运行会重建/)).toBeTruthy()
    expect(api.page).not.toHaveBeenCalled()
    expect(api.aiIdentify).not.toHaveBeenCalled()
  })

  it('requires a deliberate confirmation, renders AI as supplemental and preserves system locks', async () => {
    vi.mocked(api.scan).mockResolvedValueOnce({ ...example, rows: example.rows.map((row) =>
      row.id === 3 ? { ...row, advice: { level: 'safe', source: 'rule', purpose: '已识别的测试缓存', impact: 'Sift 不会执行回收。' } } : row,
    ) })
    vi.mocked(api.aiConfig).mockResolvedValueOnce({ base_url: 'https://example.test/v1', model: 'fixture', has_key: true })
    vi.mocked(api.aiIdentify).mockResolvedValueOnce({ level: 'safe', source: 'ai', purpose: '模拟模型回复', impact: '不改变锁定。' })
    const list = await start()
    fireEvent.click(within(list).getByText('Windows'))
    expect(within(list).getByText('已识别的测试缓存')).toBeTruthy()
    expect(screen.getByText(/Sift 不会执行回收/)).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: 'AI 识别用途' }))
    const dialog = await screen.findByRole('dialog', { name: 'AI 识别用途' })
    expect(within(dialog).getByText(/不会读取或发送文件正文/)).toBeTruthy()
    expect(api.aiIdentify).not.toHaveBeenCalled()
    fireEvent.click(within(dialog).getByRole('button', { name: '确认发送并识别' }))
    expect(await screen.findByText('模拟模型回复')).toBeTruthy()
    expect(screen.getByText('AI 识别 · 仅供参考')).toBeTruthy()
    expect((screen.getByRole('button', { name: '移入回收站' }) as HTMLButtonElement).disabled).toBe(true)
    expect(api.aiIdentify).toHaveBeenCalledWith('demo-run', 3, 'https://example.test/v1', 'fixture')
    expect(api.recycle).not.toHaveBeenCalled()
  })
})

describe('AI settings recovery and stale selection', () => {
  it('does not open a consent prompt for a row the user has left', async () => {
    let finish!: (config: {base_url: string; model: string; has_key: boolean}) => void
    vi.mocked(api.aiConfig).mockImplementationOnce(() => new Promise((resolve) => { finish = resolve }))
    const list = await start()
    fireEvent.click(within(list).getByText('Windows'))
    fireEvent.click(screen.getByRole('button', { name: 'AI 识别用途' }))
    fireEvent.click(within(list).getByText('note.txt'))
    await act(async () => finish({ base_url: 'https://example.test/v1', model: 'fixture', has_key: true }))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(api.aiIdentify).not.toHaveBeenCalled()
  })

  it('offers clearing corrupted configuration without making any model requests', async () => {
    vi.mocked(api.aiConfig).mockRejectedValueOnce('配置读取失败')
    vi.mocked(api.aiClear).mockResolvedValueOnce(undefined)
    render(<App />)
    fireEvent.click(screen.getByRole('button', { name: 'AI 设置' }))
    const dialog = await screen.findByRole('dialog', { name: 'AI 设置' })
    expect(await within(dialog).findByRole('alert')).toBeTruthy()
    fireEvent.click(within(dialog).getByRole('button', { name: '清空配置' }))
    expect(await within(dialog).findByText(/已清空配置/)).toBeTruthy()
    expect(api.aiClear).toHaveBeenCalledTimes(1)
    expect(api.aiTest).not.toHaveBeenCalled()
    expect(api.aiIdentify).not.toHaveBeenCalled()
  })
})

describe('UI language switching', () => {
  it('toggles instantaneously between Chinese and English and persists preference', async () => {
    localStorage.removeItem('sift.lang')
    render(<App />)
    await screen.findByText('磁盘概览')
    fireEvent.click(screen.getByRole('button', { name: 'Switch to English' }))
    expect(await screen.findByText('Disk Overview')).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Disk Analysis' })).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Large Files' })).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Safe Cleanup' })).toBeTruthy()
    expect(localStorage.getItem('sift.lang')).toBe('en')
    fireEvent.click(screen.getByRole('button', { name: '切换为中文' }))
    expect(await screen.findByText('磁盘概览')).toBeTruthy()
    localStorage.removeItem('sift.lang')
  })
})

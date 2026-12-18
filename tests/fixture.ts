// Synthetic, fully in-memory data. The release build does not import this module.
import type { Advice, AiConfig, Directory, Progress } from '../src/api'
const fixtureAdvice: Advice[] = [
  { level: 'caution', purpose: '代码开发项目', impact: '删除将移除项目文件，请先备份。', source: 'content' },
  { level: 'keep', purpose: 'Windows 系统目录', impact: '系统运行所需，不能回收。', source: 'rule' },
  { level: 'caution', purpose: '视频与录屏素材', impact: '若无备份，回收后素材可能无法取回。', source: 'content' },
  { level: 'safe', purpose: '虚构的可重建缓存', impact: '这是测试数据，不接触实际磁盘。', source: 'rule' },
]
const sampleConfig: AiConfig = { base_url: 'http://127.0.0.1:11434/v1', model: 'fixture-model', has_key: false }
const GiB = 1024 ** 3
const rows = [
  ['开发项目', 142],
  ['Windows', 92],
  ['视频素材', 64],
  ['安装包', 52],
  ['归档资料', 31],
  ['Pictures', 27],
  ['开发手册.pdf', 17],
  ['照片与视频.zip', 14],
  ['学习资料', 11],
  ['非常非常长的名字很长很长超长的测试数据文件 2026-12-16.tar', 8],
  ...Array.from({ length: 180 }, (_, i) => ['dataset-' + i + '-payload.bin', 720 / (100 + i * 100)]),
].map(([name, amount], i) => ({
  id: i + 1,
  name: String(name),
  path: 'T:\\' + name,
  files: i < 6 ? 100 + i * 11 : 1,
  bytes: Math.round(Number(amount) * GiB),
  dir: i < 6,
  skipped: i === 1 ? 2 : 0,
  protected: i === 1 ? '系统或应用数据受保护' : null,
  advice: fixtureAdvice[i] ?? null,
}))
const base: Directory = {
  runId: 'qa',
  directoryId: 0,
  path: 'T:\\',
  crumbs: [{ id: 0, name: 'T:\\' }],
  files: rows.reduce((n, r) => n + r.files, 0),
  bytes: rows.reduce((n, r) => n + r.bytes, 0),
  elapsedMs: 1300,
  count: rows.length,
  offset: 0,
  pageSize: 150,
  rows: rows.slice(0, 150),
  tiles: [],
  skipped: 2,
}
let report: (p: Progress) => void
export const api = {
  native: true,
  restart: async () => {
    throw new Error('仅测试，不请求权限')
  },
  disks: async () => [
    {
      id: 'one',
      name: '系统',
      fastCapable: true,
      elevated: false,
      mount: 'T:\\',
      removable: false,
      filesystem: 'NTFS',
      available: 143 * GiB,
      total: 650 * GiB,
    },
    {
      id: 'two',
      name: '资料',
      mount: 'U:\\',
      removable: false,
      filesystem: 'NTFS',
      available: 772 * GiB,
      total: 1024 * GiB,
    },
  ],
  pick: async () => null,
  progress: async (fn: (p: Progress) => void) => {
    report = fn
    return () => {}
  },
  scan: async (_rootId: string, runId: string) => {
    report({
      current: 'T:\\开发项目\\数据工具',
      runId,
      files: 4123,
      bytes: 235.76 * GiB,
      skipped: 2,
      organizing: false,
    })
    await new Promise((resolve) => setTimeout(resolve, 155))
    const partial = rows.slice(0, 5).map(({ id, name, bytes, dir }) => ({ id, name, bytes, dir }))
    report({
      current: 'T:\\开发项目\\数据工具',
      runId,
      files: 9753,
      bytes: partial.reduce((n, t) => n + t.bytes, 0) + 8 * GiB,
      skipped: 2,
      organizing: false,
      partial,
      count: 28,
    })
    await new Promise((resolve) => setTimeout(resolve, 870))
    return base
  },
  page: async (_runId: string, id: number, offset: number) =>
    id === 0
      ? { ...base, offset, rows: rows.slice(offset, offset + 150), tiles: rows.slice(0, 150) }
      : {
          ...base,
          directoryId: id,
          path: rows[id - 1].path,
          crumbs: [...base.crumbs, { id, name: rows[id - 1].name }],
          count: 0,
          files: 0,
          bytes: 0,
          skipped: 0,
          rows: [],
        },
  aiConfig: async () => sampleConfig,
  aiIdentify: async (): Promise<Advice> => ({ level: 'caution', purpose: '模拟识别结果', impact: '仅供测试。', source: 'ai' }),
  cancel: async () => {},
  recycle: async () => false,
  reveal: async () => {},
  close: async () => {},
  radar: async () => [
    {
      id: 2,
      name: 'fixture-large.zip',
      path: 'T:\\fixture-large.zip',
      bytes: 950000000,
      kind: 'archive',
      protected: null,
      advice: fixtureAdvice[2],
    },
  ],
  junkScan: async () => ({
    scanId: 'synthetic-junk',
    readonly: false,
    candidates: [
      {
        id: 1,
        name: 'dry-run.tmp',
        path: 'T:\\Temp\\dry-run.tmp',
        kind: 'temp',
        bytes: 654321,
        files: 1,
        modifiedMs: 1700000000000,
      },
    ],
  }),
  junkRecycle: async () => ({ recycledIds: [1], recycledBytes: 654321, errors: [] }),
  binStats: async () => ({ items: 5, bytes: 2048, readonly: false }),
  binOpen: async () => {},
  binEmpty: async () => ({ items: 0, bytes: 0, readonly: false }),
}

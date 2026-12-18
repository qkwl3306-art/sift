import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { withPaths, type WireDirectory } from './wire'

export interface Source {
  id: string
  mount: string
}
export interface Disk extends Source {
  name: string
  total: number
  available: number
  filesystem: string
  removable: boolean
  readOnly?: boolean
  elevated?: boolean
  fastCapable?: boolean
}
interface Stats {
  files: number
  bytes: number
  skipped: number
}
export interface Preview {
  id: number
  name: string
  bytes: number
  dir: boolean
}
export interface Progress extends Stats {
  mft?: boolean
  count?: number
  partial?: Preview[]
  runId: string
  current: string
  organizing: boolean
}
export type AdviceLevel = 'safe' | 'caution' | 'keep' | 'unknown'
export interface Advice {
  level: AdviceLevel
  purpose: string
  impact: string
  source: 'rule' | 'content' | 'ai'
}
export interface AiConfig {
  base_url: string
  model: string
  has_key: boolean
}
export interface Item extends Stats {
  advice?: Advice | null
  id: number
  name: string
  path: string
  dir: boolean
  protected: string | null
}
export interface ScanDiagnostics {
  fallback_reason?: string | null
  index_read_ms?: number | null
  tree_build_ms?: number | null
  first_screen_ms?: number | null
  mft_attempt_ms?: number | null
}
export interface Directory extends Stats {
  diagnostics?: ScanDiagnostics | null
  mft?: boolean
  fallback?: boolean
  elevated?: boolean
  runId: string
  directoryId: number
  path: string
  crumbs: { id: number; name: string }[]
  elapsedMs: number
  count: number
  offset: number
  pageSize: number
  rows: Item[]
  tiles: Item[]
}

export type RadarKind = 'all' | 'video' | 'archive' | 'installer' | 'model' | 'other'
export interface RadarItem {
  advice?: Advice | null
  id: number
  name: string
  path: string
  bytes: number
  kind: Exclude<RadarKind, 'all'>
  protected: string | null
}
export interface JunkItem {
  id: number
  name: string
  path: string
  kind: string
  bytes: number
  modifiedMs?: number | null
  files: number
}
export interface JunkScan {
  scanId: string
  candidates: JunkItem[]
  warnings?: string[]
  skipped?: number
  readonly: boolean
}
export interface JunkReport {
  recycledIds: number[]
  recycledBytes: number
  errors: { id: number; message: string }[]
}
export interface BinStats {
  items: number
  bytes: number
  readonly: boolean
}

export const api = {
  radar: (runId: string, kind: RadarKind, minBytes: number) =>
    invoke<RadarItem[]>('radar_list', { runId, kind, minBytes }),
  junkScan: (pickDeveloperRoot: boolean) => invoke<JunkScan | null>('junk_scan', { pickDeveloperRoot }),
  junkRecycle: (scanId: string, ids: number[]) => invoke<JunkReport>('junk_recycle', { scanId, ids }),
  binStats: () => invoke<BinStats>('bin_stats'),
  binOpen: () => invoke<void>('bin_open'),
  binEmpty: () => invoke<BinStats>('bin_empty_confirmed'),
  aiConfig: () => invoke<AiConfig | null>('ai_config'),
  aiSave: (baseUrl: string, model: string, apiKey: string | null) =>
    invoke<void>('ai_save', { baseUrl, model, apiKey }),
  aiClear: () => invoke<void>('ai_clear'),
  aiTest: () => invoke<void>('ai_test'),
  aiIdentify: (runId: string, id: number, expectedBaseUrl: string, expectedModel: string) =>
    invoke<Advice>('ai_identify', { runId, id, expectedBaseUrl, expectedModel }),
  native: isTauri(),
  restart: () => invoke<void>('restart_elevated'),
  disks: () => invoke<Disk[]>('list_disks'),
  pick: () => invoke<Source | null>('choose_folder'),
  progress: (cb: (p: Progress) => void) =>
    listen<Progress>('scan:progress', (event) => cb(event.payload)),
  scan: (rootId: string, runId: string) =>
    invoke<WireDirectory>('scan', { rootId, runId }).then(withPaths),
  close: (runId: string) => invoke<void>('close_scan', { runId }),
  cancel: (runId: string) => invoke<void>('cancel_scan', { runId }),
  page: (runId: string, directoryId: number, offset = 0) =>
    invoke<WireDirectory>('read_directory', { runId, directoryId, offset }).then(withPaths),
  reveal: (runId: string, id: number) => invoke<void>('reveal', { runId, id }),
  recycle: (runId: string, id: number) => invoke<boolean>('recycle', { runId, id }),
}

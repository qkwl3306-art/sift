import {
  ChevronRight,
  FolderSearch,
  Home,
  LayoutDashboard,
  LockKeyhole,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import type { AdviceLevel, Directory, Item } from '../api'
import { formatBytes } from '../layout'
import { Treemap } from './Treemap'
import { RankList } from './RankList'
import { ScanDiagnostics } from './ScanDiagnostics'
import { AdviceDetails, AiIdentifyButton, type AiActions } from './FileAdvice'

interface Props {
  view: Directory
  busy: boolean
  home: () => void
  rescan: () => void
  read: (directoryId: number, offset?: number) => void
  reveal: (id: number) => void
  recycle: (id: number) => void
  ai: AiActions
  filter: AdviceLevel | 'all'
  setFilter: (value: AdviceLevel | 'all') => void
}

export function Results({ view, busy, home, rescan, read, reveal, recycle, ai, filter, setFilter }: Props) {
  const [mapFocus, hoverMap] = useState<number | null>(null)
  const [listFocus, hoverList] = useState<number | null>(null)
  const [selected, setSelected] = useState<Item | null>(null)
  const { selectionChanged } = ai
  function select(item: Item | null) {
    selectionChanged(item?.id ?? null)
    setSelected(item)
  }
  const current = useRef<HTMLButtonElement>(null)
  const focus = mapFocus ?? listFocus ?? selected?.id ?? null
  const locked = selected?.protected !== null && selected !== null
  const why = !selected
    ? '从右侧选择项目，或点击色块进入文件夹'
    : locked
      ? selected.protected || '未确认此项目能否移入回收站'
      : null
  const { crumbs, directoryId } = view
  const duration =
    view.elapsedMs < 1000 ? view.elapsedMs + ' 毫秒' : (view.elapsedMs / 1000).toFixed(1) + ' 秒'
  useEffect(() => {
    current.current?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' })
    const key = (e: KeyboardEvent) => {
      if (busy || e.defaultPrevented || (e.target instanceof Element && e.target.closest('[role="dialog"], input, textarea, select'))) return
      if (e.key === 'Escape') select(null)
      else if (e.key === 'Backspace' && crumbs.length > 1) {
        e.preventDefault()
        read(crumbs.at(-2)!.id)
      }
    }
    document.addEventListener('keydown', key)
    return () => document.removeEventListener('keydown', key)
  }, [busy, crumbs, read, selectionChanged])

  return (
    <main className="results">
      <div className="results-heading">
        <nav className="crumbs" aria-label="路径">
          <button className="icon" onClick={home} disabled={busy} aria-label="磁盘概览">
            <Home size={17} />
          </button>
          {crumbs.map(({ id, name }) => (
            <div key={id} className="crumb">
              <ChevronRight size={14} className="muted shrink-0" />
              <button
                title={name}
                className="truncate"
                disabled={busy || id === directoryId}
                ref={id === directoryId ? current : undefined}
                aria-current={id === directoryId ? 'page' : undefined}
                onClick={() => read(id)}
              >
                {name}
              </button>
            </div>
          ))}
        </nav>
        <button
          className="button quiet shrink-0"
          onClick={rescan}
          title="重新扫描所选根目录"
          disabled={busy}
        >
          <RefreshCw size={14} />
          重新扫描
        </button>
      </div>
      <div className="split">
        <section className="panel map-panel">
          <div className="pane-heading flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 shrink-0">
              <LayoutDashboard size={16} className="accent" />
              <h2>空间分布</h2>
            </div>
            <div
              className="folder-summary truncate"
              title={
                view.bytes.toLocaleString() +
                ' 字节（逻辑大小） · ' +
                view.files.toLocaleString() +
                ' 个文件'
              }
            >
              <strong>{formatBytes(view.bytes)}</strong> · {view.files.toLocaleString()} 个文件
            </div>
          </div>
          <Treemap
            view={view}
            active={focus}
            onHover={hoverMap}
            disabled={busy}
            onPick={(item) => (item.dir ? read(item.id) : select(item))}
          />
          <div className="map-foot flex items-center gap-2 justify-between">
            <ScanDiagnostics view={view} />
            <span
              className="truncate"
              title="按文件逻辑大小统计；硬链接、压缩、稀疏文件可能导致与实际磁盘占用不同。"
            >
              {view.mft
                ? 'MFT 极速 · 系统文件保护中'
                : view.fallback
                  ? '已回退至多线程扫描'
                  : '多线程扫描'}{' '}
              · 逻辑大小
            </span>
            <span className="flex items-center gap-3 shrink-0">
              {view.skipped > 0 && (
                <span className="warning" title="跳过无权限、不可读或重解析点，不计入合计。">
                  已跳过 {view.skipped.toLocaleString()} 项
                </span>
              )}
              <span>扫描用时 {duration}</span>
            </span>
          </div>
        </section>
        <RankList
          view={view}
          active={focus}
          selected={selected?.id ?? null}
          hoverFromMap={mapFocus}
          disabled={busy}
          filter={filter}
          changeFilter={(level) => { select(null); hoverList(null); setFilter(level) }}
          onHover={hoverList}
          select={select}
          enter={(id) => read(id)}
          page={(offset) => read(directoryId, offset)}
        />
      </div>
      <section className={'selected-actions flex items-center gap-4' + (selected ? ' has-advice' : '')}>
        <div className="flex-1 min-w-0">
          {selected && (
            <div className="picked-name truncate" title={selected.path} dir="auto">
              {selected.path}
            </div>
          )}
          <div className={'selected-info flex items-center gap-1.5' + (locked ? ' warning' : '')}>
            {locked || selected?.protected ? (
              <LockKeyhole size={14} className="shrink-0" />
            ) : (
              <ShieldCheck size={15} className="shrink-0" />
            )}
            <span className="truncate" title={why ?? selected?.path}>
              {why ??
                formatBytes(selected!.bytes) +
                  ' · ' +
                  (selected!.dir ? selected!.files.toLocaleString() + ' 个文件 · ' : '') +
                  '操作前会再次确认'}
            </span>
          </div>
          {selected && <AdviceDetails row={selected} ai={ai} />}
        </div>
        <div className="flex items-center gap-2 shrink-0 selected-buttons">
          {selected && <AiIdentifyButton row={selected} ai={ai} disabled={busy} />}
          <button
            className="button secondary"
            aria-label="在资源管理器中定位"
            onClick={() => selected && reveal(selected.id)}
            disabled={!selected || busy}
          >
            <FolderSearch size={16} />
            资源管理器定位
          </button>
          <button
            className="button danger"
            onClick={() => selected && !why && recycle(selected.id)}
            disabled={!!why || busy}
            title={why ?? '仅移入回收站，不永久删除'}
          >
            <Trash2 size={16} />
            移入回收站
          </button>
        </div>
      </section>
    </main>
  )
}

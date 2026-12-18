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
import { translateText, useI18n } from '../i18n'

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
  const { lang, t } = useI18n()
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
    ? t.selectHint
    : locked
      ? translateText(selected.protected || '', lang) || t.lockedImpact
      : null
  const { crumbs, directoryId } = view
  const duration =
    view.elapsedMs < 1000
      ? `${view.elapsedMs} ${lang === 'en' ? 'ms' : '毫秒'}`
      : `${(view.elapsedMs / 1000).toFixed(1)} ${lang === 'en' ? 's' : '秒'}`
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
        <nav className="crumbs" aria-label={t.pathAria}>
          <button className="icon" onClick={home} disabled={busy} aria-label={t.homeAria}>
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
          title={t.rescanTitle}
          disabled={busy}
        >
          <RefreshCw size={14} />
          {t.rescan}
        </button>
      </div>
      <div className="split">
        <section className="panel map-panel">
          <div className="pane-heading flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 shrink-0">
              <LayoutDashboard size={16} className="accent" />
              <h2>{t.spaceDist}</h2>
            </div>
            <div
              className="folder-summary truncate"
              title={`${view.bytes.toLocaleString()} B · ${view.files.toLocaleString()} ${t.filesUnit}`}
            >
              <strong>{formatBytes(view.bytes)}</strong> · {view.files.toLocaleString()} {t.filesUnit}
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
              title={t.logicalSizeTitle}
            >
              {view.mft
                ? t.mftLabel
                : view.fallback
                  ? t.fallbackLabel
                  : t.ordinaryLabel}{' '}
              · {t.logicalSize}
            </span>
            <span className="flex items-center gap-3 shrink-0">
              {view.skipped > 0 && (
                <span className="warning" title={t.skippedTitle}>
                  {t.skippedItems(view.skipped.toLocaleString())}
                </span>
              )}
              <span>{t.scanElapsed(duration)}</span>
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
                  (selected!.dir ? `${selected!.files.toLocaleString()} ${t.filesUnit} · ` : '') +
                  t.confirmBeforeAction}
            </span>
          </div>
          {selected && <AdviceDetails row={selected} ai={ai} />}
        </div>
        <div className="flex items-center gap-2 shrink-0 selected-buttons">
          {selected && <AiIdentifyButton row={selected} ai={ai} disabled={busy} />}
          <button
            className="button secondary"
            aria-label={lang === 'en' ? t.revealInExplorer : '在资源管理器中定位'}
            onClick={() => selected && reveal(selected.id)}
            disabled={!selected || busy}
          >
            <FolderSearch size={16} />
            {t.revealInExplorer}
          </button>
          <button
            className="button danger"
            onClick={() => selected && !why && recycle(selected.id)}
            disabled={!!why || busy}
            title={why ?? t.moveToRecycleBinTitle}
          >
            <Trash2 size={16} />
            {t.moveToRecycleBin}
          </button>
        </div>
      </section>
    </main>
  )
}

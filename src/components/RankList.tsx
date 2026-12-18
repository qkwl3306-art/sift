import { ChevronLeft, ChevronRight, File, Folder, LockKeyhole } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import type { AdviceLevel, Directory, Item } from '../api'
import { formatBytes, percent } from '../layout'
import { colorFor } from './Treemap'
import { AdviceBadge, existingAdvice } from './FileAdvice'
import { translateText, useI18n } from '../i18n'

type Props = {
  view: Directory
  active: number | null
  selected: number | null
  hoverFromMap: number | null
  disabled: boolean
  filter: AdviceLevel | 'all'
  changeFilter: (level: AdviceLevel | 'all') => void
  onHover: (id: number | null) => void
  select: (item: Item) => void
  enter: (id: number) => void
  page: (offset: number) => void
}

export function RankList({
  view,
  active,
  selected,
  hoverFromMap,
  onHover,
  select,
  enter,
  page,
  disabled,
  filter,
  changeFilter,
}: Props) {
  const { lang, t } = useI18n()
  const list = useRef<HTMLUListElement>(null)
  const { offset, pageSize, count } = view

  const rows = useMemo(
    () => filter === 'all' ? view.rows : view.rows.filter((row) => existingAdvice(row).level === filter),
    [filter, view.rows],
  )
  // Match the CSS row box. Only a viewport and three extra rows on either
  // side mount icons, handlers and accessibility nodes, even on a 150-item page.
  const stride = 56,
    overscan = 3
  const [scroll, setScroll] = useState(0)
  const [height, setHeight] = useState(450)
  const first = Math.max(0, Math.floor(scroll / stride) - overscan)
  const end = Math.min(rows.length, Math.ceil((scroll + height) / stride) + overscan)
  useEffect(() => {
    const el = list.current
    if (!el) return
    const observer = new ResizeObserver(() => setHeight(el.clientHeight || 450))
    observer.observe(el)
    return () => observer.disconnect()
  }, [])
  useEffect(() => {
    if (hoverFromMap === null) return
    const idx = rows.findIndex((row) => row.id === hoverFromMap),
      el = list.current
    if (idx < 0 || !el) return
    const top = idx * stride,
      bottom = top + stride + 10
    if (top < el.scrollTop) el.scrollTop = top
    else if (bottom > el.scrollTop + height) el.scrollTop = bottom - height
    setScroll(el.scrollTop)
  }, [hoverFromMap, rows, height])

  return (
    <section className="rank panel">
      <div className="pane-heading flex items-center justify-between">
        <h2>{t.sizeRanking}</h2>
        <span className="muted text-xs">{filter === 'all' ? t.totalItems(count.toLocaleString()) : t.matchedItems(rows.length)}</span>
      </div>
      <div className="advice-filters" role="group" aria-label={t.filterByAdviceAria}>
        {(['all', 'safe', 'caution', 'keep', 'unknown'] as const).map((level) => (
          <button
            key={level}
            type="button"
            data-level={level}
            aria-pressed={filter === level}
            disabled={disabled}
            onClick={() => {
              if (list.current) list.current.scrollTop = 0
              setScroll(0)
              changeFilter(level)
            }}
          >
            {level === 'all' ? t.all : t.adviceLabels[level]}
          </button>
        ))}
      </div>
      <ul
        ref={list}
        className="rank-scroll"
        aria-label={t.sizeRanking}
        onScroll={(e) => setScroll(e.currentTarget.scrollTop)}
      >
        {first > 0 && <li aria-hidden="true" role="presentation" style={{ height: first * stride }} />}
        {rows.slice(first, end).map((row, j) => {
          const i = first + j
          const Icon = row.dir ? Folder : File
          const color = colorFor(offset + i)
          return (
            <li
              key={row.id}
              className="rank-row"
              data-row={row.id}
              aria-posinset={filter === 'all' ? offset + i + 1 : i + 1}
              aria-setsize={filter === 'all' ? count : rows.length}
              data-active={active === row.id}
              onMouseEnter={() => onHover(row.id)}
              onMouseLeave={() => onHover(null)}
            >
              <button
                className="rank-select"
                disabled={disabled}
                aria-pressed={selected === row.id}
                title={[row.path, formatBytes(row.bytes), row.protected ? translateText(row.protected, lang) : null].filter(Boolean).join(' · ')}
                onClick={() => select(row)}
                onDoubleClick={() => row.dir && enter(row.id)}
                onFocus={() => onHover(row.id)}
                onBlur={() => onHover(null)}
              >
                <Icon className="shrink-0" size={18} strokeWidth={1.4} fill={row.dir ? color : 'none'} />
                <div className="rank-descriptor">
                  <div className="flex items-center gap-1 min-w-0">
                    <span className="truncate" dir="auto">
                      {row.name}
                    </span>
                    {row.protected && (
                      <LockKeyhole aria-label={t.protectedLabel} size={11} className="shrink-0 muted" />
                    )}
                  </div>
                  <AdviceBadge advice={existingAdvice(row)} />
                  <div className="rank-meter">
                    <div style={{ width: percent(row.bytes, view.bytes) + '%', background: color }} />
                  </div>
                </div>
                <span className="rank-size">{formatBytes(row.bytes)}</span>
              </button>
              {row.dir ? (
                <button
                  className="icon enter"
                  disabled={disabled}
                  aria-label={t.openItemAria(row.name)}
                  title={t.enterFolderTitle}
                  onClick={() => enter(row.id)}
                >
                  <ChevronRight size={15} />
                </button>
              ) : (
                <span className="spacer" />
              )}
            </li>
          )
        })}
        {end < rows.length && (
          <li aria-hidden="true" role="presentation" style={{ height: (rows.length - end) * stride }} />
        )}
        {!rows.length && <li className="muted text-sm p-5 text-center">{filter === 'all' ? t.noItems : t.noFilteredItems}</li>}
      </ul>
      {count > pageSize && (
        <div className="pager flex items-center justify-between text-xs">
          <span>
            {offset + 1}–{Math.min(offset + pageSize, count)} / {count.toLocaleString()}
          </span>
          <div className="flex gap-1">
            <button
              className="icon"
              aria-label={t.prevPage}
              disabled={disabled || offset === 0}
              onClick={() => page(offset - pageSize)}
            >
              <ChevronLeft size={16} />
            </button>
            <button
              className="icon"
              aria-label={t.nextPage}
              disabled={disabled || offset + pageSize >= count}
              onClick={() => page(offset + pageSize)}
            >
              <ChevronRight size={16} />
            </button>
          </div>
        </div>
      )}
    </section>
  )
}

import { ChevronLeft, ChevronRight, File, Folder, LockKeyhole } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import type { AdviceLevel, Directory, Item } from '../api'
import { formatBytes, percent } from '../layout'
import { colorFor } from './Treemap'
import { AdviceBadge, adviceLabels, existingAdvice } from './FileAdvice'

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
        <h2>大小排行</h2>
        <span className="muted text-xs">{filter === 'all' ? '共 ' + count.toLocaleString() + ' 项' : '本页命中 ' + rows.length + ' 项'}</span>
      </div>
      <div className="advice-filters" role="group" aria-label="按建议筛选本页">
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
            {level === 'all' ? '全部' : adviceLabels[level]}
          </button>
        ))}
      </div>
      <ul
        ref={list}
        className="rank-scroll"
        aria-label="大小排行"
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
                title={[row.path, formatBytes(row.bytes), row.protected].filter(Boolean).join(' · ')}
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
                      <LockKeyhole aria-label="受保护" size={11} className="shrink-0 muted" />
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
                  aria-label={'打开 ' + row.name}
                  title="进入文件夹"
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
        {!rows.length && <li className="muted text-sm p-5 text-center">{filter === 'all' ? '暂无项目' : '本页没有符合该建议的项目'}</li>}
      </ul>
      {count > pageSize && (
        <div className="pager flex items-center justify-between text-xs">
          <span>
            {offset + 1}–{Math.min(offset + pageSize, count)} / {count.toLocaleString()}
          </span>
          <div className="flex gap-1">
            <button
              className="icon"
              aria-label="上一页"
              disabled={disabled || offset === 0}
              onClick={() => page(offset - pageSize)}
            >
              <ChevronLeft size={16} />
            </button>
            <button
              className="icon"
              aria-label="下一页"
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

import { useEffect, useMemo, useRef, useState } from 'react'
import type { MouseEvent } from 'react'
import { FileStack } from 'lucide-react'
import type { Directory, Item } from '../api'
import { formatBytes, percent, squarify, visibleTiles } from '../layout'
import { useI18n } from '../i18n'

const palette = [
  '#afa2f4',
  '#90d7be',
  '#ffbd98',
  '#9dc2f8',
  '#f3a9c0',
  '#f1d485',
  '#95d4e1',
  '#c1b7fb',
  '#b3dfbc',
  '#ecb79c',
]
export const colorFor = (rank: number) => palette[rank % palette.length]

function textAtWidth(text: string, width: number, font: number) {
  let used = 0,
    value = ''
  for (const char of text) {
    used += char.charCodeAt(0) > 255 ? font : font * 0.63
    if (used > width - font) return value + '…'
    value += char
  }
  return text
}

type Props = {
  view: Directory
  active: number | null
  onHover: (id: number | null) => void
  onPick: (item: Item) => void
  disabled: boolean
}
export function Treemap({ view, active, onHover, onPick, disabled }: Props) {
  const { t } = useI18n()
  const host = useRef<HTMLDivElement>(null)
  const tipElement = useRef<HTMLDivElement>(null)
  const [bounds, setBounds] = useState({ width: 620, height: 390 })
  const [tip, setTip] = useState<{ name: string; bytes: number; x: number; y: number } | null>(null)
  const { width, height } = bounds
  const tiles = useMemo(
    () =>
      squarify(
        visibleTiles(view.offset === 0 ? view.rows : view.tiles, view.bytes, view.count, width, height),
        width,
        height,
      ),
    [view, width, height],
  )

  useEffect(() => {
    const el = host.current
    if (!el) return
    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry.contentRect
      if (width > 0 && height > 0) setBounds({ width, height })
    })
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  function position(event: MouseEvent) {
    const box = host.current?.getBoundingClientRect()
    if (!box) return { x: 0, y: 0 }
    const mx = event.clientX - box.left,
      my = event.clientY - box.top
    const tipWidth = tipElement.current?.offsetWidth || 300
    const tipHeight = tipElement.current?.offsetHeight || 154
    return {
      x: Math.max(6, Math.min(mx + 14, width - tipWidth - 6)),
      y: my + tipHeight + 18 > height ? Math.max(6, my - tipHeight - 13) : my + 14,
    }
  }
  // Pointer movement should only reposition one tooltip, not rebuild every SVG tile.
  function moveTip(event: MouseEvent) {
    if (!tipElement.current) return
    const { x, y } = position(event)
    tipElement.current.style.transform = 'translate3d(' + x + 'px,' + y + 'px,0)'
  }
  function reset() {
    setTip(null)
    onHover(null)
  }
  const aggregated = active !== null && !tiles.some((t) => t.item.row?.id === active)
  return (
    <div className="map-host" ref={host}>
      {tiles.length === 0 ? (
        <div className="empty-map">
          <FileStack size={28} strokeWidth={1.5} />
          {view.count > 0
            ? t.emptyZero
            : view.skipped
              ? t.emptyUnreadable
              : t.emptyFolder}
        </div>
      ) : (
        <svg
          className="treemap"
          width="100%"
          height="100%"
          role="group"
          aria-label={t.treemapAria}
          onMouseLeave={reset}
        >
          {tiles.map(({ item, x, y, width: w, height: h }, rank) => {
            const row = item.row,
              selected = row ? row.id === active : aggregated
            const label = row?.name ?? t.otherSmallItems(item.rest.toLocaleString())
            const font = w > 205 && h > 110 ? 18 : w > 140 && h > 90 ? 15 : 13
            const pad = font === 18 ? 16 : 10
            const showLabel = w > 62 && h > 32
            const showSize = w > 100 && h > 58
            const large = showSize && w > 155 && h > 104
            const gap = Math.min(2.3, w * 0.11, h * 0.11)
            const inset = selected ? Math.min(1, w * 0.06, h * 0.06) : 0
            const choose = () => {
              if (!disabled && row) {
                reset()
                onPick(row)
              }
            }
            const events = {
              'aria-label': row ? (row.dir ? t.openPrefix : t.selectPrefix) + label : label,
              role: row ? 'button' : 'img',
              tabIndex: row && !disabled ? 0 : undefined,
              'aria-disabled': row ? disabled : undefined,
              onFocus: () => onHover(row?.id ?? null),
              onBlur: reset,
              onClick: choose,
              onKeyDown: (e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault()
                  choose()
                }
              },
              onMouseEnter: (e) => {
                onHover(row?.id ?? null)
                setTip({ name: row?.path ?? label, bytes: item.bytes, ...position(e) })
              },
              onMouseMove: moveTip,
              onMouseLeave: reset,
              className: 'tile' + (selected ? ' selected' : '') + (row ? ' clickable' : ''),
            } satisfies React.SVGProps<SVGElement>
            // Unlabelled tiles need no container or SVG transform. Keep the
            // same hover, keyboard and hit target with a single DOM element.
            if (!showLabel)
              return (
                <rect
                  key={row?.id ?? 'rest'}
                  {...events}
                  x={x + gap + inset}
                  y={y + gap + inset}
                  rx={Math.min(10, h * 0.13, w * 0.13)}
                  width={Math.max(0, w - 2 * (gap + inset))}
                  height={Math.max(0, h - 2 * (gap + inset))}
                  fill={row ? colorFor(rank) : '#ccd0dc'}
                  stroke={selected ? 'var(--fg)' : undefined}
                  strokeWidth={selected ? 2.3 : undefined}
                />
              )
            return (
              <g key={row?.id ?? 'rest'} {...events} transform={'translate(' + x + ' ' + y + ')'}>
                <rect
                  x={gap + inset}
                  y={gap + inset}
                  rx={Math.min(10, h * 0.13, w * 0.13)}
                  width={Math.max(0, w - 2 * (gap + inset))}
                  height={Math.max(0, h - 2 * (gap + inset))}
                  fill={row ? colorFor(rank) : '#ccd0dc'}
                />
                {showLabel && (
                  <text
                    className="map-name"
                    x={pad}
                    y={showSize ? pad + font : h / 2 + 4}
                    fontSize={font}
                  >
                    {textAtWidth(label, w - 2 * pad, font)}
                  </text>
                )}
                {showSize && (
                  <text
                    className="map-value"
                    x={pad}
                    y={pad + font + 21}
                    fontSize={font === 18 ? 14 : 12}
                  >
                    {formatBytes(item.bytes)}
                  </text>
                )}
                {large && (
                  <text className="map-share" x={pad} y={h - pad - 2} fontSize="13">
                    {percent(item.bytes, view.bytes).toFixed(1)}%
                  </text>
                )}
                {large && row?.dir && (
                  <path
                    d="M0 12 12 0M2 0H12V10"
                    transform={'translate(' + (w - 33) + ' ' + (h - 32) + ')'}
                    fill="none"
                    stroke="#232139"
                    strokeWidth="1.65"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                )}
              </g>
            )
          })}
        </svg>
      )}
      {tip && (
        <div
          ref={tipElement}
          role="tooltip"
          style={{ left: 0, top: 0, transform: 'translate3d(' + tip.x + 'px,' + tip.y + 'px,0)' }}
          className="map-tip"
        >
          <p dir="auto">{tip.name}</p>
          <span>
            {formatBytes(tip.bytes)} · {percent(tip.bytes, view.bytes).toFixed(2)}%
          </span>
        </div>
      )}
    </div>
  )
}

import { memo, useLayoutEffect, useRef, useState } from 'react'
import { Square, Radio } from 'lucide-react'
import type { Progress } from '../api'
import { formatBytes, squarify, visibleTiles } from '../layout'
import { colorFor } from './Treemap'
import { useI18n } from '../i18n'

// A preview has no result capability or actions. It never replaces a valid
// final snapshot; incoming stats in between ticks don't rebuild this SVG.
const LiveMap = memo(function LiveMap({ frame }: { frame: Progress }) {
  const { t } = useI18n()
  const host = useRef<HTMLDivElement>(null)
  const [size, setSize] = useState({ width: 660, height: 220 })
  useLayoutEffect(() => {
    const element = host.current
    if (!element) return
    const watch = new ResizeObserver(([event]) => {
      const { width, height } = event.contentRect
      if (width > 0 && height > 0) setSize({ width, height })
    })
    watch.observe(element)
    return () => watch.disconnect()
  }, [])
  const rows = frame.partial ?? []
  const { width, height } = size
  const tiles = squarify(
    visibleTiles(rows, frame.bytes, frame.count ?? rows.length, width, height),
    width,
    height,
  )
  return (
    <div ref={host} className="live-map">
      <svg role="img" aria-label={t.liveMapAria} width="100%" height="100%">
        {tiles.map(({ item, x, y, width: w, height: h }, index) => {
          const label = item.row?.name ?? t.otherSmallFiles
          const max = Math.floor((w - 22) / 13)
          const title = Array.from(label)
          const gap = Math.min(2, w / 6, h / 6)
          return (
            <g key={item.row?.id ?? 'other'} transform={'translate(' + x + ' ' + y + ')'}>
              <title>{label + ' · ' + formatBytes(item.bytes)}</title>
              <rect
                x={gap}
                y={gap}
                width={w - 2 * gap}
                height={h - 2 * gap}
                rx={Math.min(w / 8, h / 8, 9)}
                fill={item.row ? colorFor(index) : '#ccd0dc'}
              />
              {max >= 4 && h > 34 && (
                <text x={11} y={23} fontSize="13" fontWeight="600">
                  {title.length > max ? title.slice(0, max - 1).join('') + '…' : label}
                </text>
              )}
              {w > 105 && h > 60 && (
                <text x={11} y={44} fontSize="12">
                  {formatBytes(item.bytes)}
                </text>
              )}
            </g>
          )
        })}
      </svg>
    </div>
  )
})

export function Scanning({
  progress,
  preview,
  cancelling,
  onCancel,
}: {
  progress: Progress
  preview: Progress | null
  cancelling: boolean
  onCancel: () => void
}) {
  const { t } = useI18n()
  const ready = preview && !!preview.partial?.length && preview.bytes > 0
  return (
    <main className="center">
      <section className={'scan-panel' + (ready ? ' live' : '')}>
        {ready ? (
          <div className="live-key">
            <Radio size={15} />
            {t.livePreview}
          </div>
        ) : (
          <div aria-hidden="true" className="sweep">
            <div />
            <div />
            <div />
            <div />
            <div />
            <div />
          </div>
        )}
        <h1>
          {cancelling
            ? t.cancelling
            : progress.organizing
              ? t.organizing
              : progress.mft
                ? t.readingMft
                : t.scanning}
        </h1>
        <p className="scan-path truncate" title={progress.current}>
          {progress.current}
        </p>
        {ready && <LiveMap frame={preview} />}
        <div className="stats">
          <div>
            <span>{t.filesScanned}</span>
            <strong>{progress.files.toLocaleString()}</strong>
          </div>
          <div>
            <span>{t.logicalSize}</span>
            <strong>{formatBytes(progress.bytes)}</strong>
          </div>
          <div>
            <span>{t.skippedCount}</span>
            <strong>{progress.skipped.toLocaleString()}</strong>
          </div>
        </div>
        <button className="button secondary" onClick={onCancel} disabled={cancelling}>
          <Square size={13} fill="currentColor" />
          {t.cancelScan}
        </button>
      </section>
    </main>
  )
}

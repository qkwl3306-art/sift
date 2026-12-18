import { memo, useLayoutEffect, useRef, useState } from 'react'
import { Square, Radio } from 'lucide-react'
import type { Progress } from '../api'
import { formatBytes, squarify, visibleTiles } from '../layout'
import { colorFor } from './Treemap'

// A preview has no result capability or actions. It never replaces a valid
// final snapshot; incoming stats in between ticks don't rebuild this SVG.
const LiveMap = memo(function LiveMap({ frame }: { frame: Progress }) {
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
      <svg role="img" aria-label="扫描中顶层空间分布预览" width="100%" height="100%">
        {tiles.map(({ item, x, y, width: w, height: h }, index) => {
          const label = item.row?.name ?? '其他小文件'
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
  const ready = preview && !!preview.partial?.length && preview.bytes > 0
  return (
    <main className="center">
      <section className={'scan-panel' + (ready ? ' live' : '')}>
        {ready ? (
          <div className="live-key">
            <Radio size={15} />
            实时预览 · 顶层目录与文件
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
            ? '正在取消…'
            : progress.organizing
              ? '正在整理结果…'
              : progress.mft
                ? '正在读取 NTFS 索引…'
                : '正在扫描…'}
        </h1>
        <p className="scan-path truncate" title={progress.current}>
          {progress.current}
        </p>
        {ready && <LiveMap frame={preview} />}
        <div className="stats">
          <div>
            <span>已扫描文件</span>
            <strong>{progress.files.toLocaleString()}</strong>
          </div>
          <div>
            <span>逻辑大小</span>
            <strong>{formatBytes(progress.bytes)}</strong>
          </div>
          <div>
            <span>已跳过</span>
            <strong>{progress.skipped.toLocaleString()}</strong>
          </div>
        </div>
        <button className="button secondary" onClick={onCancel} disabled={cancelling}>
          <Square size={13} fill="currentColor" />
          取消扫描
        </button>
      </section>
    </main>
  )
}

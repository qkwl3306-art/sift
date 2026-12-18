import { useEffect, useState } from 'react'
import { api, type RadarKind, type RadarItem } from '../api'
import { formatBytes } from '../layout'
import { AdviceBadge, AdviceDetails, AiIdentifyButton, existingAdvice, type AiActions } from './FileAdvice'

const kinds: Record<RadarKind, string> = {
  all: '全部',
  video: '视频',
  archive: '压缩包',
  installer: '安装包与镜像',
  model: '模型与数据',
  other: '其他',
}
interface Props {
  runId?: string
  revision: number
  busy: boolean
  ai: AiActions

  onScan: () => void
  reveal: (id: number) => void
  recycle: (row: RadarItem) => void
}
export function Radar({ runId, revision, busy, onScan, reveal, recycle, ai }: Props) {
  const [picked, setPicked] = useState<{ key: string; id: number }>()
  const [kind, setKind] = useState<RadarKind>('all')
  const [min, setMin] = useState(0)
  const [result, setResult] = useState<{ key: string; rows: RadarItem[]; error?: string }>()
  const key = JSON.stringify([runId, revision, kind, min])
  useEffect(() => {
    if (!runId) return
    let active = true
    void api.radar(runId, kind, min).then(
      (rows) => {
        if (active) setResult({ key, rows })
      },
      (error) => {
        if (active) setResult({ key, rows: [], error: String(error) })
      },
    )
    return () => {
      active = false
    }
  }, [runId, key, kind, min])
  const matching = result?.key === key ? result : undefined
  const selected = picked?.key === key ? matching?.rows.find((row) => row.id === picked.id) : undefined
  return (
    <main className="tool-page">
      <div className="tool-heading">
        <h1>大文件雷达</h1>
        <p>查看最近一次扫描中的大文件。筛选结果按大小排序，最多显示 100 项。</p>
      </div>
      {!runId ? (
        <section className="tool-card">
          <h2>先完成一次扫描</h2>
          <p>雷达复用已有数据，不会额外扫描磁盘。</p>
          <button className="button secondary" disabled={busy} onClick={onScan}>
            前往磁盘分析
          </button>
        </section>
      ) : (
        <>
          <section className="tool-card tool-filters" aria-label="筛选">
            <label>
              文件分类
              <select
                value={kind}
                disabled={busy}
                onChange={(e) => { ai.selectionChanged(null); setKind(e.target.value as RadarKind) }}
              >
                {Object.entries(kinds).map(([k, label]) => (
                  <option key={k} value={k}>
                    {label}
                  </option>
                ))}
              </select>
            </label>
            <label>
              大小门槛
              <select value={min} disabled={busy} onChange={(e) => { ai.selectionChanged(null); setMin(Number(e.target.value)) }}>
                <option value={0}>不限制</option>
                <option value={100000000}>&gt; 100 MB</option>
                <option value={500000000}>&gt; 500 MB</option>
                <option value={1000000000}>&gt; 1 GB</option>
              </select>
            </label>
          </section>
          <section className="tool-card" aria-label="大文件列表">
            {!matching ? (
              <p role="status">正在筛选……</p>
            ) : matching.error ? (
              <p role="alert">{matching.error}</p>
            ) : !matching.rows.length ? (
              <p>没有符合条件的文件。</p>
            ) : (
              <ul className="tool-list">
                {matching.rows.map((row) => (
                  <li key={row.id} className="tool-row" data-selected={row.id === selected?.id}>
                    <div className="tool-path">
                      <button type="button" className="radar-file-name" aria-pressed={row.id === selected?.id} aria-label={'查看用途：' + row.name} onClick={() => { ai.selectionChanged(row.id); setPicked({ key, id: row.id }) }}><strong dir="auto">{row.name}</strong></button>
                      <AdviceBadge advice={existingAdvice(row)} />
                      <small dir="auto">{row.path}</small>
                      {row.protected && <small className="warning">{row.protected}</small>}
                    </div>
                    <span className="tool-size">
                      {formatBytes(row.bytes)}
                      <small>{kinds[row.kind] ?? kinds.other}</small>
                    </span>
                    <div className="tool-actions">
                      <button
                        className="button secondary"
                        disabled={busy}
                        onClick={() => reveal(row.id)}
                        aria-label={'在资源管理器中定位：' + row.name}
                      >
                        定位
                      </button>
                      <button
                        className="button danger"
                        disabled={busy || row.protected !== null}
                        title={
                          row.protected === null
                            ? '系统将要求确认'
                            : row.protected || '未确认此项目能否移入回收站'
                        }
                        onClick={() => recycle(row)}
                        aria-label={'移入回收站：' + row.name}
                      >
                        回收
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </section>
          {selected && (
            <section className="tool-card radar-advice-details" aria-label="选中文件用途">
              <div className="min-w-0 flex-1">
                <div className="picked-name truncate" title={selected.path}>{selected.path}</div>
                {selected.protected && <div className="warning">{selected.protected}</div>}
                <AdviceDetails row={selected} ai={ai} />
              </div>
              <AiIdentifyButton row={selected} ai={ai} disabled={busy} />
            </section>
          )}
        </>
      )}
    </main>
  )
}

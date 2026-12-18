import { useEffect, useState } from 'react'
import { api, type RadarKind, type RadarItem } from '../api'
import { formatBytes } from '../layout'
import { AdviceBadge, AdviceDetails, AiIdentifyButton, existingAdvice, type AiActions } from './FileAdvice'
import { translateText, useI18n } from '../i18n'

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
  const { lang, t } = useI18n()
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
        <h1>{t.radarTitle}</h1>
        <p>{t.radarDesc}</p>
      </div>
      {!runId ? (
        <section className="tool-card">
          <h2>{t.radarEmptyTitle}</h2>
          <p>{t.radarEmptyDesc}</p>
          <button className="button secondary" disabled={busy} onClick={onScan}>
            {t.goToAnalysis}
          </button>
        </section>
      ) : (
        <>
          <section className="tool-card tool-filters" aria-label={t.filterAria}>
            <label>
              {t.fileCategory}
              <select
                value={kind}
                disabled={busy}
                onChange={(e) => { ai.selectionChanged(null); setKind(e.target.value as RadarKind) }}
              >
                {Object.entries(t.radarKinds).map(([k, label]) => (
                  <option key={k} value={k}>
                    {label}
                  </option>
                ))}
              </select>
            </label>
            <label>
              {t.sizeThreshold}
              <select value={min} disabled={busy} onChange={(e) => { ai.selectionChanged(null); setMin(Number(e.target.value)) }}>
                <option value={0}>{t.noLimit}</option>
                <option value={100000000}>&gt; 100 MB</option>
                <option value={500000000}>&gt; 500 MB</option>
                <option value={1000000000}>&gt; 1 GB</option>
              </select>
            </label>
          </section>
          <section className="tool-card" aria-label={t.radarListAria}>
            {!matching ? (
              <p role="status">{t.filtering}</p>
            ) : matching.error ? (
              <p role="alert">{matching.error}</p>
            ) : !matching.rows.length ? (
              <p>{t.noMatchingFiles}</p>
            ) : (
              <ul className="tool-list">
                {matching.rows.map((row) => (
                  <li key={row.id} className="tool-row" data-selected={row.id === selected?.id}>
                    <div className="tool-path">
                      <button type="button" className="radar-file-name" aria-pressed={row.id === selected?.id} aria-label={(lang === 'en' ? 'Inspect purpose: ' : '查看用途：') + row.name} onClick={() => { ai.selectionChanged(row.id); setPicked({ key, id: row.id }) }}><strong dir="auto">{row.name}</strong></button>
                      <AdviceBadge advice={existingAdvice(row)} />
                      <small dir="auto">{row.path}</small>
                      {row.protected && <small className="warning">{translateText(row.protected, lang)}</small>}
                    </div>
                    <span className="tool-size">
                      {formatBytes(row.bytes)}
                      <small>{t.radarKinds[row.kind] ?? t.radarKinds.other}</small>
                    </span>
                    <div className="tool-actions">
                      <button
                        className="button secondary"
                        disabled={busy}
                        onClick={() => reveal(row.id)}
                        aria-label={t.locateAria(row.name)}
                      >
                        {t.locate}
                      </button>
                      <button
                        className="button danger"
                        disabled={busy || row.protected !== null}
                        title={
                          row.protected === null
                            ? t.confirmBeforeAction
                            : translateText(row.protected, lang) || t.lockedImpact
                        }
                        onClick={() => recycle(row)}
                        aria-label={t.recycleAria(row.name)}
                      >
                        {t.recycleShort}
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </section>
          {selected && (
            <section className="tool-card radar-advice-details" aria-label={lang === 'en' ? 'Selected file purpose' : '选中文件用途'}>
              <div className="min-w-0 flex-1">
                <div className="picked-name truncate" title={selected.path}>{selected.path}</div>
                {selected.protected && <div className="warning">{translateText(selected.protected, lang)}</div>}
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

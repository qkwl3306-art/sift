import { useEffect, useRef, useState } from 'react'
import { api, type BinStats, type JunkScan } from '../api'
import { formatBytes } from '../layout'
import { useI18n } from '../i18n'

const labels: Record<string, string> = {
  temp: '临时文件',
  node_modules: 'node_modules',
  target: 'target',
  '.venv': '.venv',
  __pycache__: '__pycache__',
  '.gradle': '.gradle',
}
type Props = {
  busy: boolean

  setBusy: (busy: boolean) => void
  invalidateAnalysis: () => void
}
type Confirm = null | 'junk' | 'bin'
export function SafeCleanup({ busy, setBusy, invalidateAnalysis }: Props) {
  const { lang, t } = useI18n()
  const mtime = (ms?: number | null) =>
    ms && Number.isFinite(ms) ? new Date(ms).toLocaleString(lang === 'en' ? 'en-US' : 'zh-CN') : t.unrecorded
  const [catalogSpent, setCatalogSpent] = useState(false)
  const [scan, setScan] = useState<JunkScan | null>(null)
  const [bin, setBin] = useState<BinStats | null>(null)
  const [selected, setSelected] = useState<number[]>([])
  const [confirm, setConfirm] = useState<Confirm>(null)
  const [fault, setFault] = useState('')
  const [binFault, setBinFault] = useState('')
  const [notice, setNotice] = useState('')
  const [failures, setFailures] = useState<string[]>([])
  const inline = useRef<HTMLButtonElement>(null)
  const returnFocus = useRef<HTMLElement | null>(null)
  const inFlight = useRef(false)
  const binEpoch = useRef(0)
  const rows = (scan?.candidates ?? []).filter((row) => Object.hasOwn(labels, row.kind))
  const checked = rows.filter((x) => selected.includes(x.id))
  const total = checked.reduce((n, x) => n + x.bytes, 0)
  const overLimit = checked.length > 200
  const grouped = new Map<string, typeof rows>()
  for (const row of rows) {
    const group = grouped.get(row.kind) ?? []
    group.push(row)
    grouped.set(row.kind, group)
  }
  const locked = !scan || scan.readonly !== false || catalogSpent
  const binLocked = !bin || bin.readonly !== false
  async function readBin() {
    const epoch = ++binEpoch.current
    try {
      const next = await api.binStats()
      if (epoch === binEpoch.current) {
        setBin(next)
        setBinFault('')
      }
    } catch (err) {
      if (epoch === binEpoch.current) {
        setBin(null)
        setBinFault(String(err))
      }
    }
  }
  useEffect(() => {
    void readBin()
    return () => {
      ++binEpoch.current
    }
  }, [])
  useEffect(() => {
    if (confirm) inline.current?.focus()
    else {
      returnFocus.current?.focus()
      returnFocus.current = null
    }
  }, [confirm])
  async function action(work: () => Promise<void>, clearNotice = true) {
    if (busy || inFlight.current) return
    inFlight.current = true
    setBusy(true)
    setFault('')
    if (clearNotice) {
      setNotice('')
      setFailures([])
    }
    try {
      await work()
    } catch (err) {
      setFault(String(err))
    } finally {
      inFlight.current = false
      setBusy(false)
    }
  }
  function request(mode: Confirm) {
    returnFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
    setConfirm(mode)
  }
  return (
    <main className="tool-page">
      <div className="tool-heading">
        <h1>{t.cleanTitle}</h1>
        <p>{t.cleanDesc}</p>
      </div>
      {scan && scan.readonly !== false && (
        <p className="warning">{t.cleanAdminHint}</p>
      )}
      {bin && bin.readonly !== false && <p className="warning">{t.cleanAdminHint}</p>}
      {fault && (
        <div className="tool-note warning" role="alert">
          {fault}
        </div>
      )}
      {notice && (
        <div className="tool-note" role="status">
          {notice}
        </div>
      )}
      {failures.length > 0 && (
        <ul className="tool-note warning" aria-label={t.unrecycledAria}>
          {failures.map((s, i) => (
            <li key={i}>{s}</li>
          ))}
        </ul>
      )}
      <section className="tool-card" aria-label={t.cleanCandidatesAria}>
        <div className="tool-bar">
          <div>
            <h2>{t.cleanCandidatesTitle}</h2>
            <p>{t.cleanCandidatesDesc}</p>
          </div>
          <div className="tool-actions">
            <button
              className="button secondary"
              disabled={busy || !!confirm}
              onClick={() =>
                void action(async () => {
                  const next = await api.junkScan(false)
                  if (next) {
                    setCatalogSpent(false)
                    setScan(next)
                    setSelected([])
                  }
                })
              }
            >
              {t.scanTemp}
            </button>
            <button
              className="button secondary"
              disabled={busy || !!confirm}
              onClick={() =>
                void action(async () => {
                  const next = await api.junkScan(true)
                  if (next) {
                    setCatalogSpent(false)
                    setScan(next)
                    setSelected([])
                  }
                })
              }
            >
              {t.chooseWorkspaceScan}
            </button>
          </div>
        </div>
        {scan?.skipped ? <p className="warning">{t.cleanSkipped(scan.skipped.toLocaleString())}</p> : null}
        {scan?.warnings?.map((text, i) => (
          <p className="warning" key={i}>
            {text}
          </p>
        ))}
        {catalogSpent && <p>{t.cleanBatchEnded}</p>}
        {scan && !rows.length ? <p>{t.cleanNoCandidates}</p> : null}
        {Array.from(grouped, ([kind, group]) => (
          <div className="clean-group" key={kind}>
            <h3>
              {t.cleanGroupSummary(kind === 'temp' ? t.cleanKindTemp : (labels[kind] ?? kind), group.length, formatBytes(group.reduce((n, x) => n + x.bytes, 0)))}
            </h3>
            <ul className="tool-list">
              {group.map((row) => (
                <li key={row.id} className="tool-row">
                  <input
                    type="checkbox"
                    aria-label={t.selectItemAria(row.name)}
                    disabled={busy || locked || !!confirm}
                    checked={selected.includes(row.id)}
                    onChange={(e) => {
                      const state = e.target.checked
                      setSelected((ids) =>
                        state ? [...ids, row.id] : ids.filter((id) => id !== row.id),
                      )
                    }}
                  />
                  <div className="tool-path">
                    <strong dir="auto">{row.name}</strong>
                    <small dir="auto">{row.path}</small>
                    <small>{t.lastModified}{mtime(row.modifiedMs)}</small>
                  </div>
                  <span className="tool-size">
                    {formatBytes(row.bytes)}
                    <small>{row.files.toLocaleString()} {t.filesUnit}</small>
                  </span>
                </li>
              ))}
            </ul>
          </div>
        ))}
        <div className="tool-bar">
          <p>
            {t.selectedSummary(checked.length, formatBytes(total))}
            {overLimit && <span className="warning">{t.overLimitWarn}</span>}
          </p>
          <button
            className="button danger"
            disabled={busy || locked || overLimit || !checked.length || !!confirm}
            onClick={() => request('junk')}
          >
            {t.moveToRecycleBin}
          </button>
        </div>
      </section>
      <section className="tool-card" aria-label={t.recycleBin}>
        <div className="tool-bar">
          <div>
            <h2>{t.recycleBin}</h2>
            {bin ? (
              <p>
                {t.binStatsText(bin.items.toLocaleString(), formatBytes(bin.bytes))}
              </p>
            ) : binFault ? (
              <p className="warning" role="alert">
                {binFault}
              </p>
            ) : (
              <p role="status">{t.readingBin}</p>
            )}
          </div>
          <div className="tool-actions">
            <button
              className="button secondary"
              disabled={busy || !!confirm}
              onClick={() => void action(readBin, false)}
            >
              {t.refreshStats}
            </button>
            <button
              className="button secondary"
              disabled={busy || !!confirm}
              onClick={() => void action(() => api.binOpen(), false)}
            >
              {t.openBin}
            </button>
            <button
              className="button danger"
              disabled={busy || !bin?.items || binLocked || !!confirm}
              onClick={() => request('bin')}
            >
              {t.emptyBin}
            </button>
          </div>
        </div>
        <p>{t.emptyBinWarn}</p>
      </section>
      {confirm && (
        <section
          className="tool-card clean-confirm"
          role="alertdialog"
          aria-modal="false"
          aria-labelledby="clean-confirm-title"
          onKeyDown={(e) => {
            if (e.key === 'Escape') setConfirm(null)
          }}
        >
          <h2 id="clean-confirm-title">
            {confirm === 'junk' ? t.confirmJunkTitle : t.confirmBinTitle}
          </h2>
          <p>
            {confirm === 'junk'
              ? t.confirmJunkDesc(checked.length, formatBytes(total))
              : t.confirmBinDesc}
          </p>
          <div className="tool-actions">
            <button className="button secondary" ref={inline} onClick={() => setConfirm(null)}>
              {t.cancel}
            </button>
            <button
              className="button danger"
              disabled={
                busy ||
                (confirm === 'junk' ? locked || overLimit || !checked.length : binLocked || !bin?.items)
              }
              onClick={() => {
                const which = confirm
                setConfirm(null)
                if (which === 'junk' && scan && !locked && !overLimit && checked.length)
                  void action(async () => {
                    setCatalogSpent(true)
                    setSelected([])
                    const result = await api.junkRecycle(
                      scan.scanId,
                      checked.map((x) => x.id),
                    )
                    const done = new Set(result.recycledIds)
                    setScan({ ...scan, candidates: rows.filter((x) => !done.has(x.id)) })
                    if (done.size) invalidateAnalysis()
                    setFailures(
                      result.errors.map(
                        (x) =>
                          (rows.find((r) => r.id === x.id)?.name ?? String(x.id)) + '：' + x.message,
                      ),
                    )
                    setNotice(t.cleanDoneNotice(done.size, formatBytes(result.recycledBytes)))
                    void readBin()
                  })
                if (which === 'bin' && !binLocked && bin?.items)
                  void action(async () => {
                    ++binEpoch.current
                    const refreshed = await api.binEmpty()
                    setBin(refreshed)
                    setBinFault('')
                    setNotice(t.binRefreshedNotice)
                  })
              }}
            >
              {confirm === 'junk' ? t.confirmMoveBin : t.confirmEmptyBin}
            </button>
          </div>
        </section>
      )}
    </main>
  )
}

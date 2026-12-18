import { useCallback, useEffect, useRef, useState } from 'react'
import {
  CircleAlert,
  CircleCheck,
  FolderOpen,
  Languages,
  LoaderCircle,
  Moon,
  Sun,
  X,
  Zap,
  ShieldCheck,
  Settings2,
} from 'lucide-react'
import { I18nProvider, useI18n } from './i18n'
import { api, type Directory, type Disk, type Progress, type Source, type RadarItem, type AdviceLevel } from './api'
import siftIcon from './assets/sift-icon.png'
import { Overview } from './components/Overview'
import { Scanning } from './components/Scanning'
import { Results } from './components/Results'
import { SafeCleanup } from './components/SafeCleanup'
import { Radar } from './components/Radar'
import { AiDialogs, useAiAdvisor } from './components/AiAdvisor'
type Tab = 'analysis' | 'radar' | 'cleanup'

type Message = { text: string; error: boolean }
const message = (error: unknown) => String(error instanceof Error ? error.message : error)
const initialTheme = () =>
  localStorage.getItem('sift.theme')
    ? localStorage.getItem('sift.theme') === 'dark'
    : !!window.matchMedia?.('(prefers-color-scheme: dark)').matches

function AppInner() {
  const { t, toggleLang } = useI18n()
  const tabs: Record<Tab, string> = { analysis: t.tabs.analysis, radar: t.tabs.radar, cleanup: t.tabs.clean }
  const [dark, setDark] = useState(initialTheme)
  const [tab, setTab] = useState<Tab>('analysis')
  const [revision, bumpRadar] = useState(0)
  const [adviceFilter, setAdviceFilter] = useState<AdviceLevel | 'all'>('all')
  const [disks, setDisks] = useState<Disk[]>([])
  const [source, setSource] = useState<Source | null>(null)
  const [progress, setProgress] = useState<Progress | null>(null)
  const [preview, setPreview] = useState<Progress | null>(null)
  const [view, setView] = useState<Directory | null>(null)
  const [notice, setNotice] = useState<Message | null>(null)
  const [busy, setBusy] = useState(api.native)
  const [cancelling, setCancelling] = useState(false)
  const advisor = useAiAdvisor(view?.runId, revision, tab, view?.directoryId, view?.offset)
  const job = useRef<{ id: string; started: boolean; cancel: boolean } | null>(null)
  const elevated = disks.some((d) => d.elevated) || !!view?.elevated
  const fastCapable = disks.some((d) => d.fastCapable)
  async function restart() {
    if (busy || view || progress || job.current || elevated || !fastCapable) return
    setBusy(true)
    setNotice(null)
    try {
      await api.restart()
    } catch (error) {
      fail(error)
      setBusy(false)
    }
  }
  const fail = (error: unknown) => setNotice({ text: message(error), error: true })
  const say = (text: string) => setNotice({ text, error: false })

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark)
    localStorage.setItem('sift.theme', dark ? 'dark' : 'light')
  }, [dark])
  useEffect(() => {
    if (!notice || notice.error) return
    const timer = window.setTimeout(() => setNotice(null), 5000)
    return () => window.clearTimeout(timer)
  }, [notice])

  const refresh = useCallback(async () => {
    setBusy(true)
    setNotice(null)
    try {
      setDisks(await api.disks())
    } catch (error) {
      fail(error)
    } finally {
      setBusy(false)
    }
  }, [])
  useEffect(() => {
    if (api.native) void refresh()
  }, [refresh])

  async function scan(target: Source) {
    if (job.current) return
    const id = crypto.randomUUID()
    job.current = { id, started: false, cancel: false }
    setSource(target)
    setView(null)
    setAdviceFilter('all')
    setNotice(null)
    setBusy(true)
    setCancelling(false)
    setPreview(null)
    setProgress({ runId: id, current: target.mount, bytes: 0, files: 0, skipped: 0, organizing: false })
    let off: (() => void) | undefined
    try {
      off = await api.progress((data) => {
        if (data.runId !== job.current?.id || job.current.cancel) return
        setProgress(data)
        // Counts update more often than the immutable, read-only partial map.
        // On engine fallback, discard the stale MFT map even before a new one arrives.
        setPreview((old) => (data.partial ? data : !!old?.mft === !!data.mft ? old : null))
      })
      if (job.current.cancel) throw 'CANCELLED'
      job.current.started = true
      const result = await api.scan(target.id, id)
      if (job.current.cancel) {
        await api.close(result.runId)
        throw 'CANCELLED'
      }
      setView(result)
    } catch (error) {
      if (message(error) === 'CANCELLED') say(t.scanCancelled)
      else fail(error)
    } finally {
      off?.()
      job.current = null
      setBusy(false)
      setProgress(null)
      setPreview(null)
      setCancelling(false)
    }
  }
  async function choose() {
    if (busy) return
    setNotice(null)
    setBusy(true)
    try {
      const target = await api.pick()
      if (target) await scan(target)
    } catch (error) {
      fail(error)
    } finally {
      setBusy(false)
    }
  }
  async function cancel() {
    const active = job.current
    if (!active || active.cancel) return
    active.cancel = true
    setCancelling(true)
    if (active.started) {
      try {
        await api.cancel(active.id)
      } catch (error) {
        if (job.current === active) {
          active.cancel = false
          setCancelling(false)
          fail(error)
        }
      }
    }
  }
  async function read(directoryId: number, offset = 0) {
    if (busy || !view) return
    setBusy(true)
    setNotice(null)
    try {
      const page = await api.page(view.runId, directoryId, offset)
      setView({
        ...page,
        diagnostics: page.diagnostics ?? (page.runId === view.runId ? view.diagnostics : null),
      })
    } catch (error) {
      fail(error)
    } finally {
      setBusy(false)
    }
  }
  async function reveal(id: number) {
    if (busy || !view) return
    setBusy(true)
    setNotice(null)
    try {
      await api.reveal(view.runId, id)
    } catch (error) {
      fail(error)
    } finally {
      setBusy(false)
    }
  }
  async function recycle(id: number, radar?: RadarItem) {
    if (busy || !view) return
    const row = radar?.id === id ? radar : [...view.rows, ...view.tiles].find((r) => r.id === id)
    if (!row || row.protected !== null) return
    setBusy(true)
    setNotice(null)
    let done = false
    try {
      done = await api.recycle(view.runId, id)
      if (done) bumpRadar((n) => n + 1)
      if (done) {
        const page = await api.page(view.runId, view.directoryId, view.offset)
        setView({
          ...page,
          diagnostics: page.diagnostics ?? (page.runId === view.runId ? view.diagnostics : null),
        })
        say(t.recycledNotice)
      }
    } catch (error) {
      if (done) {
        setView(null)
        fail(t.recycleRefreshError)
      } else fail(error)
    } finally {
      setBusy(false)
    }
  }

  async function goHome() {
    if (busy || !view) return
    setBusy(true)
    try {
      await api.close(view.runId)
      setView(null)
      setSource(null)
      await refresh()
    } catch (error) {
      fail(error)
    } finally {
      setBusy(false)
    }
  }
  return (
    <div className={'shell ' + (view && tab === 'analysis' ? 'show-results' : '')}>
      <header className="topbar flex items-center justify-between">
        <div className="flex items-center gap-3">
          <img src={siftIcon} alt="" className="brand-icon" width={28} height={28} aria-hidden="true" />
          <span className="brand">Sift</span>
          <span className="brand-tag">{t.brandTag}</span>
        </div>
        <div className="flex items-center gap-3">
          {elevated ? (
            <span className="speed-hint" title={t.adminProtectedTitle}>
              <ShieldCheck size={14} />
              {t.adminProtected}
            </span>
          ) : tab === 'analysis' && !view && !progress && fastCapable ? (
            <button
              className="button quiet speed-button"
              disabled={busy}
              onClick={restart}
              title={t.restartAdminTitle}
            >
              <Zap size={15} />
              {t.restartAdmin}
            </button>
          ) : null}
          {api.native && <button type="button" className="button quiet ai-settings-trigger" onClick={advisor.openSettings} title={t.aiSettingsTitle}><Settings2 size={15} aria-hidden="true" />{t.aiSettings}</button>}
          {view && busy && <LoaderCircle size={16} className="animate-spin muted" />}
          {view && tab === 'analysis' && (
            <button className="button quiet" onClick={choose} disabled={busy}>
              <FolderOpen size={16} />
              {t.chooseFolder}
            </button>
          )}
          <button
            type="button"
            onClick={toggleLang}
            className="button quiet lang-toggle"
            title={t.switchLangLabel}
            aria-label={t.switchLangLabel}
          >
            <Languages size={15} aria-hidden="true" />
            {t.switchLangText}
          </button>
          <button
            onClick={() => setDark(!dark)}
            className="icon theme"
            title={dark ? t.switchLight : t.switchDark}
            aria-label={dark ? t.switchLight : t.switchDark}
          >
            {dark ? <Sun size={18} /> : <Moon size={18} />}
          </button>
        </div>
      </header>
      {api.native && (
        <nav className="tool-nav" aria-label="Sift">
          {(Object.keys(tabs) as Tab[]).map((key) => (
            <button
              key={key}
              type="button"
              className="button quiet"
              aria-current={tab === key ? 'page' : undefined}
              disabled={busy && tab !== key}
              onClick={() => {
                if (!busy) {
                  setNotice(null)
                  setTab(key)
                }
              }}
            >
              {tabs[key]}
            </button>
          ))}
        </nav>
      )}
      {!api.native ? (
        <main className="center">
          <div className="empty-panel">{t.nativeOnly}</div>
        </main>
      ) : tab === 'radar' ? (
        <Radar
          ai={advisor.actions}
          runId={view?.runId}
          revision={revision}
          busy={busy}

          onScan={() => setTab('analysis')}
          reveal={reveal}
          recycle={(row) => void recycle(row.id, row)}
        />
      ) : tab === 'cleanup' ? (
        <SafeCleanup
          busy={busy}

          setBusy={setBusy}
          invalidateAnalysis={() => {
            setView(null)
            setSource(null)
            bumpRadar((n) => n + 1)
          }}
        />
      ) : progress ? (
        <Scanning progress={progress} preview={preview} cancelling={cancelling} onCancel={cancel} />
      ) : view && source ? (
        <Results
          ai={advisor.actions}
          filter={adviceFilter}
          setFilter={setAdviceFilter}
          key={view.runId + ':' + view.directoryId + ':' + view.offset + ':' + view.count}
          view={view}
          busy={busy}
          home={goHome}
          rescan={() => scan(source)}
          read={read}
          reveal={reveal}
          recycle={recycle}
        />
      ) : (
        <Overview disks={disks} busy={busy} scan={scan} pick={choose} refresh={refresh} />
      )}
      <AiDialogs advisor={advisor} />
      {advisor.error && !advisor.dialog && !notice && (
        <div className="toast error" role="alert"><CircleAlert size={16} /><span>{advisor.error}</span><button type="button" className="icon" aria-label="关闭 AI 提示" onClick={advisor.dismissError}><X size={15} /></button></div>
      )}
      {notice && (
        <div
          className={'toast ' + (notice.error ? 'error' : '')}
          role={notice.error ? 'alert' : 'status'}
        >
          {notice.error ? <CircleAlert size={16} /> : <CircleCheck size={16} />}
          <span>{notice.text}</span>
          <button className="icon" aria-label={t.closeNotice} onClick={() => setNotice(null)}>
            <X size={15} />
          </button>
        </div>
      )}
    </div>
  )
}

export default function App() {
  return (
    <I18nProvider>
      <AppInner />
    </I18nProvider>
  )
}

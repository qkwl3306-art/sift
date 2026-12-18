import { useEffect, useRef, useState } from 'react'
import { api, type BinStats, type JunkScan } from '../api'
import { formatBytes } from '../layout'

const labels: Record<string, string> = {
  temp: '临时文件',
  node_modules: 'node_modules',
  target: 'target',
  '.venv': '.venv',
  __pycache__: '__pycache__',
  '.gradle': '.gradle',
}
const mtime = (ms?: number | null) =>
  ms && Number.isFinite(ms) ? new Date(ms).toLocaleString('zh-CN') : '未记录'
type Props = {
  busy: boolean

  setBusy: (busy: boolean) => void
  invalidateAnalysis: () => void
}
type Confirm = null | 'junk' | 'bin'
export function SafeCleanup({ busy, setBusy, invalidateAnalysis }: Props) {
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
        <h1>安全清理</h1>
        <p>候选项目不会自动勾选。常规清理只移入回收站，清空回收站是单独的操作。</p>
      </div>
      {scan && scan.readonly !== false && (
        <p className="warning">当前 Windows 权限不允许回收已选项目。</p>
      )}
      {bin && bin.readonly !== false && <p className="warning">当前 Windows 权限不允许清空回收站。</p>}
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
        <ul className="tool-note warning" aria-label="未回收的项目">
          {failures.map((s, i) => (
            <li key={i}>{s}</li>
          ))}
        </ul>
      )}
      <section className="tool-card" aria-label="可回收项目">
        <div className="tool-bar">
          <div>
            <h2>清理候选</h2>
            <p>只检查超过 24 小时的临时文件，以及所选工作目录的已知缓存。</p>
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
              扫描临时文件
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
              选择工作目录并扫描
            </button>
          </div>
        </div>
        {scan?.skipped ? <p className="warning">已跳过 {scan.skipped.toLocaleString()} 项。</p> : null}
        {scan?.warnings?.map((text, i) => (
          <p className="warning" key={i}>
            {text}
          </p>
        ))}
        {catalogSpent && <p>清理批次已结束，再次操作前请重新扫描候选。</p>}
        {scan && !rows.length ? <p>此次没有找到清理候选。</p> : null}
        {Array.from(grouped, ([kind, group]) => (
          <div className="clean-group" key={kind}>
            <h3>
              {labels[kind] ?? kind} · {group.length} 项 ·{' '}
              {formatBytes(group.reduce((n, x) => n + x.bytes, 0))}
            </h3>
            <ul className="tool-list">
              {group.map((row) => (
                <li key={row.id} className="tool-row">
                  <input
                    type="checkbox"
                    aria-label={'选择 ' + row.name}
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
                    <small>最后修改：{mtime(row.modifiedMs)}</small>
                  </div>
                  <span className="tool-size">
                    {formatBytes(row.bytes)}
                    <small>{row.files.toLocaleString()} 个文件</small>
                  </span>
                </li>
              ))}
            </ul>
          </div>
        ))}
        <div className="tool-bar">
          <p>
            已选 {checked.length} 项 · {formatBytes(total)}
            {overLimit && <span className="warning"> · 每批最多 200 项，请取消部分勾选。</span>}
          </p>
          <button
            className="button danger"
            disabled={busy || locked || overLimit || !checked.length || !!confirm}
            onClick={() => request('junk')}
          >
            移入回收站
          </button>
        </div>
      </section>
      <section className="tool-card" aria-label="回收站">
        <div className="tool-bar">
          <div>
            <h2>回收站</h2>
            {bin ? (
              <p>
                {bin.items.toLocaleString()} 项 · {formatBytes(bin.bytes)}
              </p>
            ) : binFault ? (
              <p className="warning" role="alert">
                {binFault}
              </p>
            ) : (
              <p role="status">正在读取回收站……</p>
            )}
          </div>
          <div className="tool-actions">
            <button
              className="button secondary"
              disabled={busy || !!confirm}
              onClick={() => void action(readBin, false)}
            >
              刷新统计
            </button>
            <button
              className="button secondary"
              disabled={busy || !!confirm}
              onClick={() => void action(() => api.binOpen(), false)}
            >
              打开回收站
            </button>
            <button
              className="button danger"
              disabled={busy || !bin?.items || binLocked || !!confirm}
              onClick={() => request('bin')}
            >
              清空回收站
            </button>
          </div>
        </div>
        <p>清空会永久删除回收站中的项目，包括其他应用移入的内容，请先检查。</p>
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
            {confirm === 'junk' ? '确认移动所选项目' : '确认永久清空回收站'}
          </h2>
          <p>
            {confirm === 'junk'
              ? '将移动 ' +
                checked.length +
                ' 个所选项目（约 ' +
                formatBytes(total) +
                '）。不会永久删除，接下来由 Windows 再确认。'
              : '此操作不可撤销。继续后仍须在 Windows 的确认窗口中批准。'}
          </p>
          <div className="tool-actions">
            <button className="button secondary" ref={inline} onClick={() => setConfirm(null)}>
              取消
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
                    setNotice(
                      '已移入回收站 ' +
                        done.size +
                        ' 项（' +
                        formatBytes(result.recycledBytes) +
                        '）。这不代表已释放磁盘空间。',
                    )
                    void readBin()
                  })
                if (which === 'bin' && !binLocked && bin?.items)
                  void action(async () => {
                    ++binEpoch.current
                    const refreshed = await api.binEmpty()
                    setBin(refreshed)
                    setBinFault('')
                    setNotice('回收站操作后已刷新统计。')
                  })
              }}
            >
              {confirm === 'junk' ? '确认移入回收站' : '继续，交给 Windows 确认'}
            </button>
          </div>
        </section>
      )}
    </main>
  )
}

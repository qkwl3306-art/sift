import { useEffect, useId, useRef, useState, type ReactNode } from 'react'
import { X } from 'lucide-react'
import { api, type Advice, type AiConfig } from '../api'
import type { AiActions } from './FileAdvice'

type Target = { runId: string; id: number; name: string; scope: string; viewScope: string }
type Dialog =
  | { kind: 'settings'; config?: AiConfig | null }
  | { kind: 'consent'; target: Target; config: AiConfig }
type Answers = { scope: string; entries: Map<number, Advice> }
type Job = { scope: string; id: number }

const reason = (error: unknown) => String(error instanceof Error ? error.message : error)

export function useAiAdvisor(runId?: string, revision = 0, tab = '', directoryId?: number, offset?: number) {
  const scope = JSON.stringify([runId, revision])
  const viewScope = JSON.stringify([scope, tab, directoryId, offset])
  const [dialog, setDialog] = useState<Dialog | null>(null)
  const [error, setError] = useState<string>()
  const [answers, setAnswers] = useState<Answers>()
  const [job, setJob] = useState<Job | null>(null)
  const scopeRef = useRef({ scope, viewScope })
  scopeRef.current = { scope, viewScope }
  const requestRef = useRef<Job | null>(null)
  const intentRef = useRef(0)
  const selectedRef = useRef<number | null>(null)
  const result = (id: number) => answers?.scope === scope ? answers.entries.get(id) : undefined
  function close() {
    intentRef.current++
    setDialog(null)
  }
  function configChanged() {
    requestRef.current = null
    setJob(null)
    setAnswers(undefined)
    setError(undefined)
  }
  function openSettings() {
    intentRef.current++
    setError(undefined)
    setDialog({ kind: 'settings' })
  }
  function selectionChanged(id: number | null) {
    if (selectedRef.current === id) return
    selectedRef.current = id
    intentRef.current++
    setError(undefined)
  }
  async function prepare(id: number, name: string) {
    if (!runId || requestRef.current?.scope === scope || result(id)) return
    selectedRef.current = id
    const intent = ++intentRef.current
    setError(undefined)
    try {
      const config = await api.aiConfig()
      if (intent !== intentRef.current || scopeRef.current.viewScope !== viewScope) return
      if (!config) {
        setDialog({ kind: 'settings', config: null })
        return
      }
      setDialog({ kind: 'consent', config, target: { runId, id, name, scope, viewScope } })
    } catch (error) {
      if (intent === intentRef.current && scopeRef.current.viewScope === viewScope) setError(reason(error))
    }
  }
  async function confirm(target: Target, config: AiConfig) {
    if (requestRef.current?.scope === target.scope || scopeRef.current.viewScope !== target.viewScope || selectedRef.current !== target.id) return
    close()
    setError(undefined)
    const active = { scope: target.scope, id: target.id }
    requestRef.current = active
    setJob(active)
    try {
      const advice = await api.aiIdentify(target.runId, target.id, config.base_url, config.model)
      if (requestRef.current === active && scopeRef.current.scope === target.scope && advice.source === 'ai') {
        setAnswers((old) => {
          const entries = new Map(old?.scope === target.scope ? old.entries : undefined)
          if (entries.size >= 256) entries.delete(entries.keys().next().value!)
          entries.set(target.id, advice)
          return { scope: target.scope, entries }
        })
      }
    } catch (error) {
      if (requestRef.current === active && scopeRef.current.viewScope === target.viewScope && selectedRef.current === target.id) setError(reason(error))
    } finally {
      if (requestRef.current === active) {
        requestRef.current = null
        setJob(null)
      }
    }
  }
  const actions: AiActions = { result, pending: job?.scope === scope ? job.id : null, identify: prepare, selectionChanged }
  const visible = dialog?.kind === 'consent' && (dialog.target.viewScope !== viewScope || dialog.target.id !== selectedRef.current) ? null : dialog
  return { actions, dialog: visible, close, confirm, openSettings, configChanged, error, dismissError: () => setError(undefined) }
}

function DialogShell({ title, children, close, busy }: { title: string; children: ReactNode; close: () => void; busy?: boolean }) {
  const ref = useRef<HTMLDivElement>(null)
  const id = useId()
  useEffect(() => {
    const prior = document.activeElement
    ref.current?.focus()
    return () => {
      if (prior instanceof HTMLElement && prior.isConnected) prior.focus()
    }
  }, [])
  return (
    <div className="ai-overlay">
      <div className="tool-card ai-dialog" role="dialog" aria-modal="true" aria-labelledby={id} tabIndex={-1} ref={ref}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            e.preventDefault()
            e.stopPropagation()
            if (!busy) close()
          }
          if (e.key !== 'Tab') return
          const items = [...e.currentTarget.querySelectorAll<HTMLElement>('button:not([disabled]), input:not([disabled]), select:not([disabled])')]
          const first = items[0]
          const last = items.at(-1)
          const current = document.activeElement
          if (!first) e.preventDefault()
          else if (e.shiftKey && (current === first || current === ref.current)) {
            e.preventDefault()
            last?.focus()
          } else if (!e.shiftKey && current === last) {
            e.preventDefault()
            first.focus()
          }
        }}>
        <div className="flex items-center justify-between gap-3">
          <h2 id={id}>{title}</h2>
          <button type="button" className="icon" aria-label="关闭弹窗" disabled={busy} onClick={close}><X size={17} /></button>
        </div>
        {children}
      </div>
    </div>
  )
}
const presets = [
  { label: '本地 Ollama', url: 'http://127.0.0.1:11434/v1', model: '' },
  { label: 'DeepSeek', url: 'https://api.deepseek.com/v1', model: 'deepseek-chat' },
  { label: 'OpenAI', url: 'https://api.openai.com/v1', model: '' },
  { label: '自定义', url: '', model: '' },
]
function Settings({ initial, close, onChange }: { initial?: AiConfig | null; close: () => void; onChange: () => void }) {
  const [saved, setSaved] = useState<AiConfig | null>(initial ?? null)
  const [url, setUrl] = useState(initial?.base_url ?? '')
  const [model, setModel] = useState(initial?.model ?? '')
  const [key, setKey] = useState('')
  const [busy, setBusy] = useState(initial === undefined)
  const [notice, setNotice] = useState<{ text: string; error: boolean }>()
  const [readError, setReadError] = useState(false)
  useEffect(() => {
    if (initial !== undefined) return
    let active = true
    void api.aiConfig().then((c) => {
      if (!active) return
      setSaved(c)
      setUrl(c?.base_url ?? '')
      setModel(c?.model ?? '')
    }, (error) => {
      if (active) {
        setReadError(true)
        setNotice({ text: reason(error), error: true })
      }
    }).finally(() => {
      if (active) setBusy(false)
    })
    return () => { active = false }
  }, [initial])
  const dirty = !!key || url.trim() !== (saved?.base_url ?? '') || model.trim() !== (saved?.model ?? '')
  async function action(kind: 'save' | 'clear' | 'test') {
    if (busy) return
    setBusy(true)
    setNotice(undefined)
    try {
      if (kind === 'test') {
        await api.aiTest()
        setNotice({ text: '连接测试通过。未发送任何磁盘信息。', error: false })
        return
      }
      if (kind === 'clear') await api.aiClear()
      else await api.aiSave(url.trim(), model.trim(), key || null)
      onChange()
      const next = kind === 'clear' ? null : await api.aiConfig()
      setSaved(next)
      setReadError(false)
      setUrl(next?.base_url ?? '')
      setModel(next?.model ?? '')
      setNotice({ text: kind === 'clear' ? '已清空配置，AI 已关闭。' : '已在本机保存。识别时仍需确认发送。', error: false })
    } catch (error) {
      setNotice({ text: reason(error), error: true })
    } finally {
      setKey('')
      setBusy(false)
    }
  }
  return (
    <DialogShell title="AI 设置" close={close} busy={busy}>
      <p>不配置也能使用离线识别。AI 仅在主动测试连接或确认识别时请求接口。确认识别会发送文件名、脱敏路径等元数据，不会读取或发送文件正文。</p>
      <form className="ai-form" onSubmit={(e) => { e.preventDefault(); void action('save') }}>
        <div className="advice-filters" role="group" aria-label="接口预设">
          {presets.map((preset) => (
            <button type="button" disabled={busy} key={preset.label} aria-pressed={url === preset.url}
              onClick={() => { setUrl(preset.url); setModel(preset.model); setKey(''); setNotice(undefined) }}>{preset.label}</button>
          ))}
        </div>
        <label>Base URL<input type="url" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://api.example.com/v1" required disabled={busy} maxLength={512} spellCheck={false} /></label>
        <label>API Key<input type="password" value={key} onChange={(e) => setKey(e.target.value)} placeholder={saved?.has_key && url.trim() === saved.base_url ? '已保存，留空保留原密钥' : '本地 Ollama 可以留空'} autoComplete="off" disabled={busy} maxLength={1024} /></label>
        <label>Model 名称<input value={model} onChange={(e) => setModel(e.target.value)} placeholder="填写服务端实际模型名称" required disabled={busy} maxLength={128} spellCheck={false} /></label>
        <p className="ai-notice">仅支持 HTTPS 或本机 HTTP。测试连接使用已保存的地址和模型，不发送文件信息。</p>
        {notice && <p className={notice.error ? 'warning' : 'muted'} role={notice.error ? 'alert' : 'status'}>{notice.text}</p>}
        <div className="ai-dialog-actions">
          <button className="button quiet" type="button" disabled={busy || (!saved && !readError)} onClick={() => void action('clear')}>清空配置</button>
          <button className="button secondary" type="button" disabled={busy || !saved || dirty} onClick={() => void action('test')}>测试连接</button>
          <button className="button primary" type="submit" disabled={busy || !url.trim() || !model.trim()}>保存配置</button>
        </div>
      </form>
    </DialogShell>
  )
}
export function AiDialogs({ advisor }: { advisor: ReturnType<typeof useAiAdvisor> }) {
  const dialog = advisor.dialog
  if (!dialog) return null
  if (dialog.kind === 'settings') return <Settings initial={dialog.config} close={advisor.close} onChange={advisor.configChanged} />
  return (
    <DialogShell title="AI 识别用途" close={advisor.close}>
      <p>要识别：<strong dir="auto">{dialog.target.name}</strong></p>
      <p className="ai-endpoint">发送到 <strong dir="ltr">{dialog.config.base_url}</strong> · {dialog.config.model}</p>
      <p>仅发送名称、脱敏路径、大小、文件数、最多 20 个子项名称及后缀体积分布。<strong>不会读取或发送文件正文。</strong> 名称仍可能包含隐私信息。</p>
      <p>AI 建议仅供参考，不改变系统保护，不会自动删除文件。</p>
      <div className="ai-dialog-actions">
        <button type="button" className="button quiet" onClick={advisor.close}>取消</button>
        <button type="button" className="button primary" onClick={() => void advisor.confirm(dialog.target, dialog.config)}>确认发送并识别</button>
      </div>
    </DialogShell>
  )
}


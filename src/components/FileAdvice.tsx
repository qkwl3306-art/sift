import { Sparkles } from 'lucide-react'
import type { Advice, AdviceLevel } from '../api'

type Target = { id: number; name: string; protected: string | null; advice?: Advice | null }
export interface AiActions {
  result: (id: number) => Advice | undefined
  pending: number | null
  identify: (id: number, name: string) => void
  selectionChanged: (id: number | null) => void
}
export const adviceLabels: Record<AdviceLevel, string> = {
  safe: '建议可删',
  caution: '按需自定',
  keep: '建议保留',
  unknown: '未知',
}
const unknown: Advice = {
  level: 'unknown',
  purpose: '未知用途 · 请打开确认',
  impact: '无法判断，请先确认用途和是否有备份。',
  source: 'rule',
}
const locked: Advice = {
  level: 'keep',
  purpose: '受保护的文件或文件夹',
  impact: '当前无法安全移入回收站。',
  source: 'rule',
}
export function existingAdvice(row: Target): Advice {
  return row.advice ?? (row.protected !== null ? locked : unknown)
}
export function AdviceBadge({ advice }: { advice: Advice }) {
  return (
    <span className="advice-line" title={advice.purpose + ' · ' + advice.impact}>
      <span className="advice-pill" data-level={advice.level}><i aria-hidden="true" />{adviceLabels[advice.level]}</span>
      <span className="truncate" dir="auto">{advice.purpose}</span>
    </span>
  )
}
export function AdviceDetails({ row, ai }: { row: Target; ai: AiActions }) {
  const offline = existingAdvice(row)
  const suggested = ai.result(row.id)
  return (
    <div className="advice-detail" aria-live="polite">
      <AdviceBadge advice={offline} />
      <span className="advice-impact" title={offline.impact}>删除影响：{offline.impact}</span>
      {suggested && <div className="ai-advice">
        <span className="muted">AI 识别 · 仅供参考</span>
        {row.protected === null ? <AdviceBadge advice={suggested} /> : <span dir="auto">{suggested.purpose}</span>}
        <span className="advice-impact" title={suggested.impact}>删除影响：{suggested.impact}</span>
      </div>}
    </div>
  )
}
export function AiIdentifyButton({ row, ai, disabled }: { row: Target; ai: AiActions; disabled: boolean }) {
  const found = ai.result(row.id)
  return (
    <button type="button" className="button quiet ai-identify" disabled={disabled || ai.pending !== null || !!found} onClick={() => ai.identify(row.id, row.name)} title="按需发送文件元数据，不读取文件内容">
      <Sparkles size={15} aria-hidden="true" />{ai.pending === row.id ? '识别中…' : found ? '已 AI 识别' : 'AI 识别用途'}
    </button>
  )
}


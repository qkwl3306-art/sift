import { Sparkles } from 'lucide-react'
import type { Advice, AdviceLevel } from '../api'
import { translateAdvice, useI18n } from '../i18n'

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
  const { lang, t } = useI18n()
  const shown = translateAdvice(advice, lang)
  return (
    <span className="advice-line" title={shown.purpose + ' · ' + shown.impact}>
      <span className="advice-pill" data-level={shown.level}><i aria-hidden="true" />{t.adviceLabels[shown.level]}</span>
      <span className="truncate" dir="auto">{shown.purpose}</span>
    </span>
  )
}
export function AdviceDetails({ row, ai }: { row: Target; ai: AiActions }) {
  const { lang, t } = useI18n()
  const offline = translateAdvice(existingAdvice(row), lang)
  const suggested = ai.result(row.id)
  const shownSuggested = suggested ? translateAdvice(suggested, lang) : undefined
  return (
    <div className="advice-detail" aria-live="polite">
      <AdviceBadge advice={offline} />
      <span className="advice-impact" title={offline.impact}>{t.impactPrefix}{offline.impact}</span>
      {shownSuggested && <div className="ai-advice">
        <span className="muted">{t.aiRefNote}</span>
        {row.protected === null ? <AdviceBadge advice={shownSuggested} /> : <span dir="auto">{shownSuggested.purpose}</span>}
        <span className="advice-impact" title={shownSuggested.impact}>{t.impactPrefix}{shownSuggested.impact}</span>
      </div>}
    </div>
  )
}
export function AiIdentifyButton({ row, ai, disabled }: { row: Target; ai: AiActions; disabled: boolean }) {
  const { t } = useI18n()
  const found = ai.result(row.id)
  return (
    <button type="button" className="button quiet ai-identify" disabled={disabled || ai.pending !== null || !!found} onClick={() => ai.identify(row.id, row.name)} title={t.askAiTitle}>
      <Sparkles size={15} aria-hidden="true" />{ai.pending === row.id ? t.analyzing : found ? t.analyzed : t.askAi}
    </button>
  )
}


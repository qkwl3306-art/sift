import { Activity } from 'lucide-react'
import { useId, useState } from 'react'
import type { Directory } from '../api'
import { useI18n, type Lang } from '../i18n'

function time(ms: number | null | undefined, lang: Lang, unrecorded: string) {
  if (typeof ms !== 'number' || !Number.isFinite(ms) || ms < 0) return unrecorded
  const locale = lang === 'en' ? 'en-US' : 'zh-CN'
  const msUnit = lang === 'en' ? ' ms' : ' 毫秒'
  const sUnit = lang === 'en' ? ' s' : ' 秒'
  if (ms < 0.01) return '< 0.01' + msUnit
  if (ms >= 1000) return (ms / 1000).toLocaleString(locale, { maximumFractionDigits: 2 }) + sUnit
  return ms.toLocaleString(locale, { maximumFractionDigits: 2 }) + msUnit
}

export function ScanDiagnostics({ view }: { view: Directory }) {
  const { lang, t } = useI18n()
  const id = useId()
  const [transient, showTransient] = useState(false)
  const [pinned, pin] = useState(false)
  const open = transient || pinned
  const d = view.diagnostics
  const fallback = !view.mft && view.fallback
  const method = view.mft
    ? t.diagMethodMft
    : fallback
      ? t.diagMethodFallback
      : t.diagMethodOrdinary
  return (
    <div className="scan-diagnostics" onMouseLeave={() => showTransient(false)}>
      <button
        type="button"
        aria-controls={id}
        aria-expanded={open}
        className="scan-diagnostics-trigger"
        onMouseEnter={() => showTransient(true)}
        onMouseLeave={(event) => {
          // On mouse movement into the card itself, its parent keeps the preview open.
          if (
            !(event.relatedTarget instanceof Node) ||
            !event.currentTarget.parentElement?.contains(event.relatedTarget)
          ) {
            showTransient(false)
          }
        }}
        onFocus={() => showTransient(true)}
        onBlur={() => showTransient(false)}
        onClick={() => {
          if (pinned) showTransient(false)
          pin(!pinned)
        }}
        onKeyDown={(event) => {
          if (event.key !== 'Escape' || !open) return
          event.stopPropagation()
          showTransient(false)
          pin(false)
        }}
      >
        <Activity size={14} aria-hidden="true" />
        {t.diagTrigger}
      </button>
      <section id={id} hidden={!open} aria-label={t.diagTitle} className="scan-diagnostics-card">
        <dl>
          <dt>{t.diagMethod}</dt>
          <dd>
            <strong>{method}</strong>
          </dd>
          {fallback && (
            <>
              <dt>{t.diagFallbackReason}</dt>
              <dd>{d?.fallback_reason?.trim() || t.diagFallbackUnknown}</dd>
              {d?.mft_attempt_ms != null && (
                <>
                  <dt>{t.diagMftAttempt}</dt>
                  <dd>{time(d.mft_attempt_ms, lang, t.unrecorded)}</dd>
                </>
              )}
            </>
          )}
          <dt>{view.mft ? t.diagReadMft : t.diagWalkIndex}</dt>
          <dd>{time(d?.index_read_ms, lang, t.unrecorded)}</dd>
          <dt>{view.mft ? t.diagBuildMft : t.diagBuildOrdinary}</dt>
          <dd>{time(d?.tree_build_ms, lang, t.unrecorded)}</dd>
          <dt>{t.diagFirstScreen}</dt>
          <dd>{time(d?.first_screen_ms, lang, t.unrecorded)}</dd>
        </dl>
        <p>{t.diagFootnote}</p>
      </section>
    </div>
  )
}

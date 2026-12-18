import { Activity } from 'lucide-react'
import { useId, useState } from 'react'
import type { Directory } from '../api'

function time(ms?: number | null) {
  if (typeof ms !== 'number' || !Number.isFinite(ms) || ms < 0) return '未记录'
  if (ms < 0.01) return '< 0.01 毫秒'
  if (ms >= 1000) return (ms / 1000).toLocaleString('zh-CN', { maximumFractionDigits: 2 }) + ' 秒'
  return ms.toLocaleString('zh-CN', { maximumFractionDigits: 2 }) + ' 毫秒'
}

export function ScanDiagnostics({ view }: { view: Directory }) {
  const id = useId()
  const [transient, showTransient] = useState(false)
  const [pinned, pin] = useState(false)
  const open = transient || pinned
  const d = view.diagnostics
  const fallback = !view.mft && view.fallback
  const method = view.mft
    ? 'MFT 极速 · 系统文件保护中'
    : fallback
      ? '多线程扫描（MFT 回退）'
      : '普通多线程扫描'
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
        扫描诊断
      </button>
      <section id={id} hidden={!open} aria-label="扫描诊断明细" className="scan-diagnostics-card">
        <dl>
          <dt>扫描方式</dt>
          <dd>
            <strong>{method}</strong>
          </dd>
          {fallback && (
            <>
              <dt>回退原因</dt>
              <dd>{d?.fallback_reason?.trim() || '未记录具体原因'}</dd>
              {d?.mft_attempt_ms != null && (
                <>
                  <dt>MFT 尝试</dt>
                  <dd>{time(d.mft_attempt_ms)}</dd>
                </>
              )}
            </>
          )}
          <dt>{view.mft ? '读取 NTFS 索引' : '遍历并建索引'}</dt>
          <dd>{time(d?.index_read_ms)}</dd>
          <dt>{view.mft ? '内存构树汇总' : '目录大小汇总'}</dt>
          <dd>{time(d?.tree_build_ms)}</dd>
          <dt>首屏数据生成</dt>
          <dd>{time(d?.first_screen_ms)}</dd>
        </dl>
        <p>首屏数据为后端生成耗时，不含界面绘制。</p>
      </section>
    </div>
  )
}

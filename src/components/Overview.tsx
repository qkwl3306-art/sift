import { ArrowUpRight, FolderOpen, HardDrive, RefreshCw, ShieldCheck, Usb } from 'lucide-react'
import type { Disk, Source } from '../api'
import { formatBytes, percent } from '../layout'
import { useI18n } from '../i18n'

type Props = {
  disks: Disk[]
  busy: boolean
  scan: (s: Source) => void
  refresh: () => void
  pick: () => void
}
const fmt = (n: number) => n.toFixed(1).replace(/\.0$/, '')

function Stack() {
  return (
    <svg aria-hidden="true" className="stack" width="350" height="208" viewBox="0 0 350 208" fill="none">
      <defs>
        <linearGradient id="edge" x1="0" x2="1" y1="0" y2=".4">
          <stop stopColor="#6c65c1" />
          <stop offset=".48" stopColor="#9285f6" />
          <stop offset=".49" stopColor="#6d66bc" />
          <stop offset="1" stopColor="#474088" />
        </linearGradient>
        <linearGradient id="glass" x1="0" x2=".85" y1="0" y2=".84">
          <stop stopColor="#efeaff" />
          <stop offset="1" stopColor="#a79dfc" />
        </linearGradient>
        <path
          id="plate"
          d="M61 58 151 12Q164 5 177 11L288 61Q304 69 289 77L200 125Q187 132 173 126L60 74Q45 66 61 58Z"
        />
      </defs>
      {[48, 26, 4].map((offset, i) => (
        <g key={i} transform={'translate(0 ' + offset + ')'}>
          <path
            d="M53 66V76Q53 82 61 86L174 138Q187 144 200 137L289 89Q297 85 297 80V69L187 121Z"
            fill="url(#edge)"
          />
          <use
            href="#plate"
            fill={i === 2 ? 'url(#glass)' : i === 1 ? '#b3aaff' : '#8278d7'}
            stroke="#ded8ff"
            strokeWidth="1.2"
          />
          <path
            d="M71 84 85 90"
            stroke={i === 1 ? '#a9f2d7' : '#ded8ff'}
            strokeWidth="3"
            strokeLinecap="round"
          />
          {i === 2 && (
            <g fill="#675bc4">
              <path d="M102 65Q98 63 103 60L155 33Q160 30 166 33L200 48 139 81Z" />
              <path d="M147 85 182 66 220 83 189 101Q184 103 178 100Z" fill="#776bde" />
              <path d="M189 62 208 52 243 68Q247 70 242 73L228 80Z" fill="#eff1ff" />
            </g>
          )}
        </g>
      ))}
    </svg>
  )
}

export function Overview({ disks, busy, scan, refresh, pick }: Props) {
  const { t } = useI18n()
  const total = disks.reduce((n, d) => n + d.total, 0)
  const free = disks.reduce((n, d) => n + d.available, 0)
  const used = total - free,
    p = percent(used, total)
  return (
    <main className="overview w-full mx-auto">
      <div className="home-heading flex items-center justify-between gap-4">
        <h1>{t.diskOverview}</h1>
        <button className="button primary" onClick={pick} disabled={busy}>
          <FolderOpen size={17} />
          {t.chooseFolder}
        </button>
      </div>
      {disks.length > 0 && (
        <section className="usage flex items-center" aria-label={t.totalCapacityAria}>
          <div className="usage-copy relative z-10">
            <span className="text-sm flex items-center gap-2">
              <span className="signal" />
              {t.totalCapacity}
            </span>
            <div className="free-number">
              {formatBytes(free)}
              <span> / {formatBytes(total)}</span>
            </div>
            <div className="usage-bar">
              <span style={{ width: p + '%' }} />
            </div>
            <div className="usage-label flex items-center justify-between gap-4">
              <span>{t.usedPrefix} {formatBytes(used)}</span>
              <span>{t.usagePrefix} {fmt(p)}%</span>
            </div>
          </div>
          <Stack />
        </section>
      )}
      <div className="device-heading flex items-center justify-between">
        <h2>
          {t.localDrives} <span className="badge">{disks.length}</span>
        </h2>
        <button className="button quiet" disabled={busy} onClick={refresh}>
          <RefreshCw size={14} className={busy ? 'animate-spin' : ''} />
          {t.refresh}
        </button>
      </div>
      {disks.length === 0 ? (
        <div role="status" className="empty-panel">
          {busy ? t.readingDisks : t.noDisks}
        </div>
      ) : (
        <div className="disk-grid">
          {disks.map((disk, i) => {
            const filled = disk.total - disk.available,
              ratio = percent(filled, disk.total)
            const Icon = disk.removable ? Usb : HardDrive
            const tone = ratio >= 90 ? 'warm' : i % 2 === 0 ? 'purple' : 'mint'
            return (
              <button
                key={disk.id}
                className={'drive ' + tone}
                disabled={busy}
                onClick={() => scan(disk)}
                aria-label={t.scanDriveAria(disk.name, disk.mount)}
              >
                <div className="flex items-center gap-3">
                  <span className="drive-icon">
                    <Icon size={22} strokeWidth={1.7} />
                  </span>
                  <div className="flex-1 min-w-0">
                    <h3 className="truncate" title={disk.name + ' (' + disk.mount + ')'}>
                      {disk.name} <span>({disk.mount.replace(/\\$/, '')})</span>
                    </h3>
                    <div className="muted mt-1 text-xs">
                      {[
                        disk.filesystem,
                        disk.elevated && disk.fastCapable
                          ? t.driveMft
                          : disk.removable || disk.readOnly
                            ? t.driveScanOnly
                            : '',
                      ]
                        .filter(Boolean)
                        .join(' · ') || t.driveLocal}
                    </div>
                  </div>
                  <span className="drive-start">
                    {t.scanAction} <ArrowUpRight size={16} />
                  </span>
                </div>
                <div className="drive-numbers flex items-baseline justify-between gap-3">
                  <div>
                    <strong>{formatBytes(disk.available)}</strong>
                    <span className="muted">{t.freeSuffix}</span>
                  </div>
                  <span className="muted">{t.totalOf(formatBytes(disk.total))}</span>
                </div>
                <div
                  className="drive-bar"
                  role="meter"
                  aria-label={t.driveUsageAria}
                  aria-valuenow={Math.round(ratio)}
                  aria-valuemin={0}
                  aria-valuemax={100}
                >
                  <span style={{ width: ratio + '%' }} />
                </div>
                <div className="mt-2 flex justify-between muted text-xs">
                  <span>{t.usedPrefix} {formatBytes(filled)}</span>
                  <span>{fmt(ratio)}%</span>
                </div>
              </button>
            )
          })}
        </div>
      )}
      <div className="privacy flex items-center gap-2">
        <ShieldCheck size={15} />
        {disks.some((d) => d.elevated) ? t.overviewAdminHint : t.overviewUserHint}
      </div>
    </main>
  )
}

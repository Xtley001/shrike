import { useShrikeStore } from '../stores/useShrikeStore'
import { clsx } from 'clsx'

function spreadColor(bps: number, threshold: number): string {
  if (bps >= threshold)           return 'cell-fire'
  if (bps >= threshold * 0.85)    return 'cell-watch'
  if (bps >= threshold * 0.60)    return 'cell-warm'
  return 'cell-cold'
}

function statusBadge(status: string) {
  const map: Record<string, string> = {
    Firing:     'badge-fire',
    Watching:   'badge-watch',
    Simulating: 'badge-sim',
    BelowMin:   'badge-dim',
  }
  return map[status] ?? 'badge-dim'
}

export function SpreadHeatmap() {
  const spreads = useShrikeStore(s => Object.values(s.spreads))

  const sorted = [...spreads].sort((a, b) => b.spreadBps - a.spreadBps)

  return (
    <div className="panel spread-panel">
      <h3 className="panel-title">Live Spreads</h3>

      {sorted.length === 0 ? (
        <div className="empty-state">Waiting for spread data…</div>
      ) : (
        <div className="spread-grid">
          {sorted.map(s => (
            <div
              key={s.pair}
              className={clsx('spread-cell', spreadColor(s.spreadBps, 65))}
            >
              <div className="spread-pair">{s.pair}</div>
              <div className="spread-bps">{s.spreadBps.toFixed(1)} bps</div>
              <div className="spread-meta">
                <span>{s.buyDex} → {s.sellDex}</span>
                <span className={clsx('spread-badge', statusBadge(s.status))}>
                  {s.status}
                </span>
              </div>
              {s.estimatedProfit !== null && (
                <div className="spread-profit">
                  ~${s.estimatedProfit.toFixed(2)} HONEY
                </div>
              )}
              {s.flashSource && (
                <div className="spread-flash">⚡ {s.flashSource}</div>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  )
}

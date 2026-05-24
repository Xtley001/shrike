import { useShrikeStore } from '../stores/useShrikeStore'

const SOURCES = [
  { key: 'HoneyUsdc', label: 'HONEY/USDC', fee: '0.05%', threshold: '65 bps', breakEven: '55 bps' },
  { key: 'HoneyWeth', label: 'HONEY/WETH', fee: '0.30%', threshold: '90 bps', breakEven: '80 bps' },
  { key: 'WbtcHoney', label: 'WBTC/HONEY', fee: '0.30%', threshold: '100 bps', breakEven: '85 bps' },
]

export function FlashSources() {
  const spreads = useShrikeStore(s => Object.values(s.spreads))

  // Tally how many firing opportunities use each flash source
  const sourceCounts: Record<string, number> = {}
  for (const s of spreads) {
    if (s.flashSource && s.status === 'Firing') {
      sourceCounts[s.flashSource] = (sourceCounts[s.flashSource] ?? 0) + 1
    }
  }

  return (
    <div className="panel flash-panel">
      <h3 className="panel-title">Flash Capital Sources</h3>
      <div className="flash-sources-grid">
        {SOURCES.map(src => {
          const active = (sourceCounts[src.key] ?? 0) > 0
          return (
            <div key={src.key} className={`flash-source-card ${active ? 'flash-active' : ''}`}>
              <div className="flash-name">{src.label}</div>
              <div className="flash-fee">Fee: {src.fee}</div>
              <div className="flash-threshold">Trigger: {src.threshold}</div>
              <div className="flash-breakeven">Break-even: {src.breakEven}</div>
              {active && (
                <div className="flash-firing">
                  🔥 {sourceCounts[src.key]} firing
                </div>
              )}
            </div>
          )
        })}
      </div>

      <div className="flash-note">
        Priority order: HONEY/USDC → HONEY/WETH → WBTC/HONEY
      </div>
    </div>
  )
}

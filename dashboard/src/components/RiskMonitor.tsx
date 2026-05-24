import { useShrikeStore } from '../stores/useShrikeStore'

export function RiskMonitor() {
  const {
    gasBudgetUsedPct, totalProfit, tradeCount,
    revertCount, contractPaused, chainHaltAlert,
  } = useShrikeStore()

  const revertRate = tradeCount > 0 ? (revertCount / tradeCount) * 100 : 0

  const gasColor =
    gasBudgetUsedPct > 85 ? '#ef4444' :
    gasBudgetUsedPct > 60 ? '#f59e0b' : '#10b981'

  return (
    <div className="panel risk-panel">
      <h3 className="panel-title">Risk Monitor</h3>

      <div className="risk-grid">
        {/* Gas Budget */}
        <div className="risk-card">
          <div className="risk-label">Daily Gas Budget</div>
          <div className="risk-bar-track">
            <div
              className="risk-bar-fill"
              style={{ width: `${gasBudgetUsedPct}%`, background: gasColor }}
            />
          </div>
          <div className="risk-value" style={{ color: gasColor }}>
            {gasBudgetUsedPct.toFixed(1)}%
          </div>
        </div>

        {/* Profit */}
        <div className="risk-card">
          <div className="risk-label">Session Profit</div>
          <div className="risk-value green">
            {totalProfit >= 0 ? '+' : ''}{totalProfit.toFixed(4)} HONEY
          </div>
        </div>

        {/* Trade Count */}
        <div className="risk-card">
          <div className="risk-label">Trades / Reverts</div>
          <div className="risk-value">
            {tradeCount}
            <span className="risk-sub"> / {revertCount} ({revertRate.toFixed(1)}%)</span>
          </div>
        </div>

        {/* Alerts */}
        <div className="risk-card">
          <div className="risk-label">Active Alerts</div>
          <div className="risk-alerts">
            {chainHaltAlert && <div className="risk-alert-item red">🚨 Chain halt</div>}
            {contractPaused && <div className="risk-alert-item amber">⏸ Contract paused</div>}
            {revertRate > 20 && <div className="risk-alert-item amber">⚠️ High revert rate</div>}
            {gasBudgetUsedPct > 90 && <div className="risk-alert-item red">⛽ Gas budget critical</div>}
            {!chainHaltAlert && !contractPaused && revertRate <= 20 && gasBudgetUsedPct <= 90 && (
              <div className="risk-alert-item green">✅ All clear</div>
            )}
          </div>
        </div>
      </div>
    </div>
  )
}

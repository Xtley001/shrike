import { useShrikeStore } from '../stores/useShrikeStore'
import { clsx } from 'clsx'

const dot = (ok: boolean) =>
  <span className={clsx('status-dot', ok ? 'dot-green' : 'dot-red')} />

export function StatusBar() {
  const {
    wsConnected, botState, lastBlockNumber, lastPipelineMs,
    nodeConnected, mempoolLive, revmReady, contractPaused,
    gasBudgetUsedPct, chainHaltAlert,
  } = useShrikeStore()

  return (
    <header className="status-bar">
      <div className="status-bar-left">
        <span className="brand">⚡ SHRIKE</span>
        <span className={clsx('bot-state', `state-${botState}`)}>
          {botState.toUpperCase()}
        </span>
        {chainHaltAlert && (
          <span className="alert-badge">🚨 CHAIN HALT</span>
        )}
        {contractPaused && (
          <span className="alert-badge warn">⏸ CONTRACT PAUSED</span>
        )}
      </div>

      <div className="status-bar-center">
        <span className="stat-item">
          Block <strong>{lastBlockNumber > 0 ? lastBlockNumber.toLocaleString() : '—'}</strong>
        </span>
        <span className="stat-item">
          Pipeline <strong>{lastPipelineMs}ms</strong>
        </span>
        <span className="stat-item">
          Gas Budget <strong>{gasBudgetUsedPct.toFixed(1)}%</strong>
        </span>
      </div>

      <div className="status-bar-right">
        <span className="indicator">{dot(wsConnected)}     WS</span>
        <span className="indicator">{dot(nodeConnected)}   Node</span>
        <span className="indicator">{dot(mempoolLive)}     Mempool</span>
        <span className="indicator">{dot(revmReady)}       revm</span>
      </div>
    </header>
  )
}

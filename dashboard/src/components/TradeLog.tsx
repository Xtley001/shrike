import { useShrikeStore } from '../stores/useShrikeStore'
import { clsx } from 'clsx'

function shortHash(h: string) {
  if (h.length < 12) return h
  return `${h.slice(0, 6)}…${h.slice(-4)}`
}

function formatTs(ts: number) {
  return new Date(ts).toLocaleTimeString([], { hour12: false })
}

export function TradeLog() {
  const trades = useShrikeStore(s => s.trades)

  return (
    <div className="panel trade-log-panel">
      <h3 className="panel-title">Trade Log</h3>

      {trades.length === 0 ? (
        <div className="empty-state">No trades yet</div>
      ) : (
        <div className="trade-log-scroll">
          <table className="trade-table">
            <thead>
              <tr>
                <th>Time</th>
                <th>Pair</th>
                <th>Status</th>
                <th>Net Profit</th>
                <th>Gas</th>
                <th>Latency</th>
                <th>Tx</th>
              </tr>
            </thead>
            <tbody>
              {trades.map(t => (
                <tr key={t.id} className={clsx('trade-row', t.status === 'reverted' ? 'row-revert' : 'row-confirm')}>
                  <td className="td-mono">{formatTs(t.timestamp)}</td>
                  <td>{t.pair}</td>
                  <td>
                    <span className={clsx('status-pill', t.status === 'confirmed' ? 'pill-ok' : 'pill-err')}>
                      {t.status}
                    </span>
                  </td>
                  <td className={clsx('td-mono', (t.netProfit ?? 0) >= 0 ? 'profit-pos' : 'profit-neg')}>
                    {t.netProfit !== null
                      ? `${t.netProfit >= 0 ? '+' : ''}${t.netProfit.toFixed(4)}`
                      : '—'}
                  </td>
                  <td className="td-mono">{t.gasUsed.toLocaleString()}</td>
                  <td className="td-mono">{t.latencyMs}ms</td>
                  <td className="td-mono td-hash">{shortHash(t.txHash)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  )
}

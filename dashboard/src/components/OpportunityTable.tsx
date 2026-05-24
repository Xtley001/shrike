// OpportunityTable.tsx — Audit §27: was missing entirely
import React from 'react'
import { useShrikeStore } from '../stores/useShrikeStore'

export const OpportunityTable: React.FC = () => {
  const { spreads } = useShrikeStore()
  const opps = Object.values(spreads)
    .filter(s => s.status === 'Firing' || s.status === 'Watching' || s.status === 'Simulating')
    .sort((a, b) => b.spreadBps - a.spreadBps)

  return (
    <div style={{ padding: '1rem', background: 'var(--bg-panel, #111)', borderRadius: '6px' }}>
      <div style={{ fontSize: '0.7rem', color: 'var(--text-muted, #666)', textTransform: 'uppercase', letterSpacing: '0.1em', marginBottom: '0.75rem' }}>
        Live Opportunities
      </div>
      {opps.length === 0 ? (
        <div style={{ fontSize: '0.75rem', color: 'var(--text-muted, #666)' }}>No active opportunities</div>
      ) : (
        <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '0.75rem', fontFamily: 'monospace' }}>
          <thead>
            <tr style={{ color: 'var(--text-muted, #666)' }}>
              <th style={{ textAlign: 'left', padding: '0.25rem 0.5rem' }}>Pair</th>
              <th style={{ textAlign: 'right', padding: '0.25rem 0.5rem' }}>Spread</th>
              <th style={{ textAlign: 'right', padding: '0.25rem 0.5rem' }}>Est. Profit</th>
              <th style={{ textAlign: 'left',  padding: '0.25rem 0.5rem' }}>Status</th>
              <th style={{ textAlign: 'left',  padding: '0.25rem 0.5rem' }}>Flash</th>
            </tr>
          </thead>
          <tbody>
            {opps.map((o) => (
              <tr key={o.pair} style={{ borderTop: '1px solid var(--border, #222)' }}>
                <td style={{ padding: '0.3rem 0.5rem' }}>{o.pair}</td>
                <td style={{ padding: '0.3rem 0.5rem', textAlign: 'right', color: 'var(--green, #4cef70)' }}>
                  {o.spreadBps}bps
                </td>
                <td style={{ padding: '0.3rem 0.5rem', textAlign: 'right' }}>
                  {o.estimatedProfit != null ? `${o.estimatedProfit.toFixed(4)} HONEY` : '—'}
                </td>
                <td style={{ padding: '0.3rem 0.5rem', color: statusColor(o.status) }}>{o.status}</td>
                <td style={{ padding: '0.3rem 0.5rem', color: 'var(--text-muted, #666)' }}>{o.flashSource ?? '—'}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  )
}

function statusColor(s: string) {
  return s === 'Firing' ? 'var(--green, #4cef70)'
       : s === 'Watching' ? 'var(--amber, #f5a623)'
       : 'var(--blue, #4c9fef)'
}

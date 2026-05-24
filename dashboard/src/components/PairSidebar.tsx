// PairSidebar.tsx — Audit §27: was missing entirely
import React from 'react'
import { useShrikeStore } from '../stores/useShrikeStore'

export const PairSidebar: React.FC = () => {
  const { spreads, selectedPair, selectPair } = useShrikeStore()
  const pairs = Object.values(spreads).sort((a, b) => b.spreadBps - a.spreadBps)

  return (
    <aside style={{
      width: '200px', flexShrink: 0,
      background: 'var(--bg-panel, #111)',
      borderRight: '1px solid var(--border, #222)',
      overflowY: 'auto',
    }}>
      <div style={{ padding: '0.5rem 0.75rem', fontSize: '0.7rem', color: 'var(--text-muted, #666)', textTransform: 'uppercase', letterSpacing: '0.1em' }}>
        Pairs
      </div>
      {pairs.length === 0 && (
        <div style={{ padding: '0.75rem', fontSize: '0.75rem', color: 'var(--text-muted, #666)' }}>
          Waiting for data…
        </div>
      )}
      {pairs.map((p) => (
        <button
          key={p.pair}
          onClick={() => selectPair(selectedPair === p.pair ? null : p.pair)}
          style={{
            width: '100%', textAlign: 'left', padding: '0.6rem 0.75rem',
            background: selectedPair === p.pair ? 'var(--bg-hover, #1e1e1e)' : 'transparent',
            border: 'none', color: 'var(--text, #fff)', cursor: 'pointer',
            borderLeft: selectedPair === p.pair ? '2px solid var(--green, #4cef70)' : '2px solid transparent',
          }}
        >
          <div style={{ fontSize: '0.75rem', fontWeight: 600 }}>{p.pair.split(' ')[0]}</div>
          <div style={{ fontSize: '0.7rem', color: statusColor(p.status) }}>
            {p.spreadBps}bps · {p.status}
          </div>
        </button>
      ))}
    </aside>
  )
}

function statusColor(status: string) {
  switch (status) {
    case 'Firing':     return 'var(--green, #4cef70)'
    case 'Watching':   return 'var(--amber, #f5a623)'
    case 'Simulating': return 'var(--blue, #4c9fef)'
    default:           return 'var(--text-muted, #666)'
  }
}

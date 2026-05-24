// StatRow.tsx — Audit §27: was missing entirely
import React from 'react'
import { useShrikeStore } from '../stores/useShrikeStore'

interface StatProps { label: string; value: string; color?: string }

const Stat: React.FC<StatProps> = ({ label, value, color }) => (
  <div style={{ textAlign: 'center' }}>
    <div style={{ fontSize: '0.65rem', color: 'var(--text-muted, #666)', textTransform: 'uppercase', letterSpacing: '0.08em' }}>
      {label}
    </div>
    <div style={{ fontSize: '1.1rem', fontWeight: 700, color: color ?? 'var(--text, #fff)', fontFamily: 'monospace' }}>
      {value}
    </div>
  </div>
)

export const StatRow: React.FC = () => {
  const { sessionPnl, winCount, tradeCount, revertCount, gasBudgetUsedPct } = useShrikeStore()
  const winRate = tradeCount > 0 ? ((winCount / tradeCount) * 100).toFixed(1) : '—'

  return (
    <div style={{
      display: 'flex', gap: '2rem', padding: '0.75rem 1.5rem',
      background: 'var(--bg-panel, #111)',
      borderBottom: '1px solid var(--border, #222)',
    }}>
      <Stat label="Session P&L"   value={`${sessionPnl >= 0 ? '+' : ''}${sessionPnl.toFixed(4)} HONEY`} color={sessionPnl >= 0 ? 'var(--green, #4cef70)' : 'var(--red, #ef4c4c)'} />
      <Stat label="Trades"        value={String(tradeCount)} />
      <Stat label="Win Rate"      value={`${winRate}%`} />
      <Stat label="Reverts"       value={String(revertCount)} color={revertCount > 0 ? 'var(--red, #ef4c4c)' : undefined} />
      <Stat label="Gas Budget"    value={`${gasBudgetUsedPct.toFixed(1)}%`} color={gasBudgetUsedPct > 80 ? 'var(--red, #ef4c4c)' : undefined} />
    </div>
  )
}

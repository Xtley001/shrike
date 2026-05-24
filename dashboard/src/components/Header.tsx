// Header.tsx — Audit §27: missing, replaced by StatusBar.tsx
// Spec §30.1 requirements: Zap icon, Radio icon, togglePause, block ticker
import React from 'react'
import { useShrikeStore } from '../stores/useShrikeStore'
import { useBotControl } from '../hooks/useBotControl'

const Zap  = () => <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor"><path d="M13 2L3 14h9l-1 8 10-12h-9l1-8z"/></svg>
const Radio = () => <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2"><circle cx="12" cy="12" r="2"/><path d="M16.24 7.76a6 6 0 010 8.49m-8.48-.01a6 6 0 010-8.49m11.31-2.82a10 10 0 010 14.14m-14.14 0a10 10 0 010-14.14"/></svg>

export const Header: React.FC = () => {
  const { botState, wsConnected, lastBlockNumber, lastPipelineMs } = useShrikeStore()
  const { pause, unpause, loading } = useBotControl()

  const isRunning = botState === 'running'

  const togglePause = () => isRunning ? pause() : unpause()

  return (
    <header style={{
      display: 'flex', alignItems: 'center', justifyContent: 'space-between',
      padding: '0.75rem 1.5rem',
      background: 'var(--bg-panel, #111)',
      borderBottom: '1px solid var(--border, #222)',
    }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
        <Zap />
        <span style={{ fontWeight: 700, letterSpacing: '0.05em' }}>SHRIKE MEV</span>
      </div>

      <div style={{ display: 'flex', alignItems: 'center', gap: '1.5rem', fontSize: '0.8rem' }}>
        <span style={{ display: 'flex', alignItems: 'center', gap: '0.25rem' }}>
          <Radio />
          {wsConnected ? 'LIVE' : 'DISCONNECTED'}
        </span>
        <span>Block #{lastBlockNumber}</span>
        <span>{lastPipelineMs}ms</span>
        <span style={{
          padding: '0.2rem 0.7rem',
          borderRadius: '4px',
          background: isRunning ? 'var(--green, #4cef70)' : 'var(--red, #ef4c4c)',
          color: '#000', fontWeight: 700, cursor: 'default',
        }}>
          {botState.toUpperCase()}
        </span>
        <button
          onClick={togglePause}
          disabled={loading}
          style={{
            padding: '0.3rem 0.9rem', borderRadius: '4px', border: 'none',
            background: 'var(--bg-hover, #222)', color: 'var(--text, #fff)',
            cursor: loading ? 'not-allowed' : 'pointer',
          }}
        >
          {loading ? '…' : isRunning ? 'Pause' : 'Resume'}
        </button>
      </div>
    </header>
  )
}

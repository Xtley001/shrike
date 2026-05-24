// LatencyGrid.tsx — Audit §27: was missing entirely
// Spec §30.4: per-stage ms vs. target, colour-coded red/amber/green
import React from 'react'
import { useShrikeStore } from '../stores/useShrikeStore'

const TARGETS: Record<string, number> = {
  pool_update:   30,
  spread_detect: 5,
  sizing:        10,
  revm_sim:      20,
  submit:        15,
}

function stageColor(ms: number, target: number) {
  const ratio = ms / target
  if (ratio <= 1.0) return 'var(--green, #4cef70)'
  if (ratio <= 1.5) return 'var(--amber, #f5a623)'
  return 'var(--red, #ef4c4c)'
}

export const LatencyGrid: React.FC = () => {
  const { pipelineStages, lastPipelineMs } = useShrikeStore()

  const stages = Object.entries(pipelineStages)

  return (
    <div style={{ padding: '1rem', background: 'var(--bg-panel, #111)', borderRadius: '6px' }}>
      <div style={{ fontSize: '0.7rem', color: 'var(--text-muted, #666)', textTransform: 'uppercase', letterSpacing: '0.1em', marginBottom: '0.75rem' }}>
        Pipeline Latency · Total {lastPipelineMs}ms
      </div>
      {stages.length === 0 ? (
        <div style={{ fontSize: '0.75rem', color: 'var(--text-muted, #666)' }}>Waiting for block…</div>
      ) : (
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(120px, 1fr))', gap: '0.75rem' }}>
          {stages.map(([stage, ms]) => {
            const target = TARGETS[stage] ?? 50
            return (
              <div key={stage} style={{ textAlign: 'center' }}>
                <div style={{ fontSize: '0.65rem', color: 'var(--text-muted, #666)', marginBottom: '0.2rem' }}>
                  {stage.replace('_', ' ')}
                </div>
                <div style={{ fontSize: '1rem', fontWeight: 700, color: stageColor(ms, target), fontFamily: 'monospace' }}>
                  {ms}ms
                </div>
                <div style={{ fontSize: '0.6rem', color: 'var(--text-muted, #666)' }}>
                  target {target}ms
                </div>
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}

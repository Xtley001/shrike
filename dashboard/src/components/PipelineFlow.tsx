import { useShrikeStore } from '../stores/useShrikeStore'

const STAGE_ORDER = ['pool_update', 'spread_detect', 'sizing', 'revm_sim', 'submit']
const STAGE_LABEL: Record<string, string> = {
  pool_update:   'Pool Update',
  spread_detect: 'Spread Detect',
  sizing:        'Binary Search',
  revm_sim:      'revm Sim',
  submit:        'Submit',
}
const STAGE_COLOR: Record<string, string> = {
  pool_update:   '#3b82f6',
  spread_detect: '#8b5cf6',
  sizing:        '#f59e0b',
  revm_sim:      '#10b981',
  submit:        '#ef4444',
}

export function PipelineFlow() {
  const { pipelineStages, lastPipelineMs } = useShrikeStore()

  let prevMs = 0
  const stages = STAGE_ORDER.map(name => {
    const endMs   = pipelineStages[name] ?? 0
    const dur     = Math.max(0, endMs - prevMs)
    prevMs        = endMs || prevMs
    return { name, endMs, dur }
  })

  const total = lastPipelineMs || 1

  return (
    <div className="panel pipeline-panel">
      <h3 className="panel-title">Pipeline Latency</h3>

      <div className="pipeline-bar-track">
        {stages.map(({ name, dur }) => (
          <div
            key={name}
            className="pipeline-segment"
            style={{
              width:      `${Math.max((dur / total) * 100, 1)}%`,
              background: STAGE_COLOR[name] ?? '#6b7280',
            }}
            title={`${STAGE_LABEL[name]}: ${dur}ms`}
          />
        ))}
      </div>

      <div className="pipeline-legend">
        {stages.map(({ name, dur }) => (
          <div key={name} className="pipeline-legend-item">
            <span
              className="legend-dot"
              style={{ background: STAGE_COLOR[name] ?? '#6b7280' }}
            />
            <span className="legend-name">{STAGE_LABEL[name]}</span>
            <span className="legend-ms">{dur}ms</span>
          </div>
        ))}
        <div className="pipeline-legend-item total">
          <span className="legend-name">TOTAL</span>
          <span className="legend-ms">{lastPipelineMs}ms</span>
        </div>
      </div>
    </div>
  )
}

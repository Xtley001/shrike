import { useShrikeStore } from '../stores/useShrikeStore'
import { useState } from 'react'
import {
  LineChart, Line, XAxis, YAxis, CartesianGrid,
  Tooltip, ResponsiveContainer, Legend,
} from 'recharts'

export function ProfitChart() {
  const chartData = useShrikeStore(s => s.chartData)
  const pairs     = Object.keys(chartData)
  const [selected, setSelected] = useState<string | null>(null)

  const activePair   = selected ?? pairs[0] ?? null
  const data         = activePair ? (chartData[activePair] ?? []) : []

  return (
    <div className="panel chart-panel">
      <div className="chart-header">
        <h3 className="panel-title">Spread History</h3>
        <div className="pair-tabs">
          {pairs.map(p => (
            <button
              key={p}
              className={`pair-tab ${activePair === p ? 'active' : ''}`}
              onClick={() => setSelected(p)}
            >
              {p.split(' ')[0]}
            </button>
          ))}
        </div>
      </div>

      {data.length === 0 ? (
        <div className="empty-state">No chart data yet</div>
      ) : (
        <ResponsiveContainer width="100%" height={200}>
          <LineChart data={data} margin={{ top: 4, right: 8, left: 0, bottom: 0 }}>
            <CartesianGrid strokeDasharray="3 3" stroke="#1e293b" />
            <XAxis
              dataKey="time"
              tick={{ fill: '#64748b', fontSize: 10 }}
              tickLine={false}
              interval="preserveStartEnd"
            />
            <YAxis
              yAxisId="bps"
              tick={{ fill: '#64748b', fontSize: 10 }}
              tickLine={false}
              label={{ value: 'bps', angle: -90, position: 'insideLeft', fill: '#64748b', fontSize: 10 }}
            />
            <YAxis
              yAxisId="profit"
              orientation="right"
              tick={{ fill: '#64748b', fontSize: 10 }}
              tickLine={false}
            />
            <Tooltip
              contentStyle={{ background: '#0f172a', border: '1px solid #1e293b', borderRadius: 6 }}
              labelStyle={{ color: '#94a3b8' }}
            />
            <Legend wrapperStyle={{ fontSize: 11, color: '#64748b' }} />
            <Line
              yAxisId="bps"
              type="monotone"
              dataKey="spreadBps"
              stroke="#8b5cf6"
              dot={false}
              strokeWidth={2}
              name="Spread (bps)"
            />
            <Line
              yAxisId="profit"
              type="monotone"
              dataKey="profit"
              stroke="#10b981"
              dot={false}
              strokeWidth={2}
              name="Est. Profit (HONEY)"
            />
          </LineChart>
        </ResponsiveContainer>
      )}
    </div>
  )
}

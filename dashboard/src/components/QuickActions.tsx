import { useState } from 'react'
import { useShrikeStore } from '../stores/useShrikeStore'
import { pauseBot, unpauseBot, patchConfig } from '../api/botControl'

export function QuickActions() {
  const botState = useShrikeStore(s => s.botState)
  const [minProfit, setMinProfit] = useState('')
  const [gas, setGas]             = useState('')
  const [msg, setMsg]             = useState('')

  async function handlePause() {
    const ok = await pauseBot()
    setMsg(ok ? '✅ Bot paused' : '❌ Pause failed')
  }

  async function handleUnpause() {
    const ok = await unpauseBot()
    setMsg(ok ? '✅ Bot resumed' : '❌ Unpause failed')
  }

  async function handleConfig(e: React.FormEvent) {
    e.preventDefault()
    const payload: Record<string, unknown> = {}
    if (minProfit) payload.min_profit_honey_wei = minProfit
    if (gas)       payload.daily_gas_budget_gwei = parseInt(gas)
    const ok = await patchConfig(payload as Parameters<typeof patchConfig>[0])
    setMsg(ok ? '✅ Config updated' : '❌ Config update failed')
    setMinProfit('')
    setGas('')
  }

  return (
    <div className="panel actions-panel">
      <h3 className="panel-title">Quick Actions</h3>

      <div className="actions-row">
        <button
          className="btn btn-danger"
          onClick={handlePause}
          disabled={botState === 'paused'}
        >
          ⏸ Pause Bot
        </button>
        <button
          className="btn btn-success"
          onClick={handleUnpause}
          disabled={botState === 'running'}
        >
          ▶ Resume Bot
        </button>
      </div>

      <form className="config-form" onSubmit={handleConfig}>
        <div className="form-row">
          <label>Min Profit (HONEY wei)</label>
          <input
            type="text"
            placeholder="1000000000000000000"
            value={minProfit}
            onChange={e => setMinProfit(e.target.value)}
            className="input-field"
          />
        </div>
        <div className="form-row">
          <label>Daily Gas Budget (gwei)</label>
          <input
            type="number"
            placeholder="1000000"
            value={gas}
            onChange={e => setGas(e.target.value)}
            className="input-field"
          />
        </div>
        <button type="submit" className="btn btn-primary">Apply Config</button>
      </form>

      {msg && <div className="action-feedback">{msg}</div>}

      <div className="actions-warning">
        ⚠️ For emergency stop: call <code>emergencyPause()</code> directly on the contract
        or <code>POST /pause</code> with your API token.
      </div>
    </div>
  )
}

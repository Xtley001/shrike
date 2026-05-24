// useBotControl.ts — Audit §28: hook was missing entirely
import { useState } from 'react'
import { pauseBot, unpauseBot, patchConfig } from '../api/botControl'

export function useBotControl() {
  const [loading, setLoading] = useState(false)
  const [error,   setError]   = useState<string | null>(null)

  const pause = async () => {
    setLoading(true); setError(null)
    const ok = await pauseBot()
    if (!ok) setError('Pause request failed')
    setLoading(false)
    return ok
  }

  const unpause = async () => {
    setLoading(true); setError(null)
    const ok = await unpauseBot()
    if (!ok) setError('Unpause request failed')
    setLoading(false)
    return ok
  }

  const updateConfig = async (cfg: { minProfitHoneyWei?: number; dailyGasBudgetGwei?: number }) => {
    setLoading(true); setError(null)
    const ok = await patchConfig(cfg)
    if (!ok) setError('Config update failed')
    setLoading(false)
    return ok
  }

  return { pause, unpause, updateConfig, loading, error }
}

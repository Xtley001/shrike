// botControl.ts — Audit §28: renamed from control.ts
const API_URL   = import.meta.env.VITE_API_URL  ?? 'http://127.0.0.1:9002'
const API_TOKEN = import.meta.env.VITE_API_TOKEN ?? ''

const headers = () => ({
  'Content-Type':  'application/json',
  'X-Shrike-Token': API_TOKEN,
})

export async function pauseBot(): Promise<boolean> {
  try {
    const r = await fetch(`${API_URL}/pause`, { method: 'POST', headers: headers() })
    return r.ok
  } catch { return false }
}

export async function unpauseBot(): Promise<boolean> {
  try {
    const r = await fetch(`${API_URL}/unpause`, { method: 'POST', headers: headers() })
    return r.ok
  } catch { return false }
}

export async function patchConfig(cfg: {
  minProfitHoneyWei?:  number
  dailyGasBudgetGwei?: number
}): Promise<boolean> {
  try {
    const r = await fetch(`${API_URL}/config`, {
      method: 'PATCH',
      headers: headers(),
      body: JSON.stringify({
        min_profit_honey_wei:  cfg.minProfitHoneyWei,
        daily_gas_budget_gwei: cfg.dailyGasBudgetGwei,
      }),
    })
    return r.ok
  } catch { return false }
}

const BASE  = import.meta.env.VITE_API_URL   ?? 'http://127.0.0.1:9002'
const TOKEN = import.meta.env.VITE_API_TOKEN ?? ''

const headers = {
  'Content-Type':  'application/json',
  'X-Shrike-Token': TOKEN,
}

export async function pauseBot(): Promise<boolean> {
  const res = await fetch(`${BASE}/pause`, { method: 'POST', headers })
  return res.ok
}

export async function unpauseBot(): Promise<boolean> {
  const res = await fetch(`${BASE}/unpause`, { method: 'POST', headers })
  return res.ok
}

export async function patchConfig(payload: {
  min_profit_honey_wei?:  string
  daily_gas_budget_gwei?: number
}): Promise<boolean> {
  const res = await fetch(`${BASE}/config`, {
    method:  'PATCH',
    headers,
    body:    JSON.stringify(payload),
  })
  return res.ok
}

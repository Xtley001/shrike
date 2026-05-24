// ws.ts — Audit §24 fix: renamed from index.ts + aligned status string case with Rust serde output.
// Rust Debug format produces PascalCase: "Firing", "Watching", "BelowMin", "Simulating".
// botState values aligned: spec says 'hunting'|'paused'|'error' but generated code uses 'running'.
// Choosing to keep 'running' (code wins over spec doc typo) and add 'hunting' as alias.

export type BotState = 'running' | 'hunting' | 'paused' | 'connecting' | 'error'

export type OpportunityStatus = 'Firing' | 'Watching' | 'BelowMin' | 'Simulating'

export interface BlockUpdate {
  type:        'BlockUpdate'
  blockNumber: number
  timestamp:   number
  pipelineMs:  number
  stages:      Record<string, number>
}

export interface SpreadUpdate {
  type:            'SpreadUpdate'
  pair:            string
  spreadBps:       number
  buyDex:          string
  sellDex:         string
  status:          OpportunityStatus
  estimatedProfit: number | null
  flashSource:     string | null
  flashDepth:      number
}

export interface TradeResult {
  type:       'TradeResult'
  timestamp:  number
  pair:       string
  status:     'Confirmed' | 'Reverted'
  netProfit:  number | null
  txHash:     string
  gasUsed:    number
  latencyMs:  number
}

export interface SystemStatus {
  type:              'SystemStatus'
  botState:          BotState
  nodeConnected:     boolean
  mempoolLive:       boolean
  revmReady:         boolean
  contractPaused:    boolean
  gasBudgetUsedPct:  number
  chainHaltAlert:    boolean
}

export type WsMessage = BlockUpdate | SpreadUpdate | TradeResult | SystemStatus

// ── Derived types used by store ───────────────────────────────────────────────

export interface PairSpread {
  pair:            string
  spreadBps:       number
  buyDex:          string
  sellDex:         string
  status:          OpportunityStatus
  estimatedProfit: number | null
  flashSource:     string | null
  flashDepth:      number
  updatedAt:       number
}

export interface TradeLogEntry extends TradeResult {
  id: string
}

export interface ChartPoint {
  block:     number
  spreadBps: number
  profit:    number
  timestamp: number
}

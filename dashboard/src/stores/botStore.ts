import { create } from 'zustand'
import type {
  BotState, PairSpread, TradeLogEntry, SystemStatus,
  BlockUpdate, SpreadUpdate, TradeResult, ChartPoint
} from '../types'

const MAX_TRADE_LOG   = 200
const MAX_CHART_POINTS = 120

interface BotStore {
  // Connection
  wsConnected:    boolean
  botState:       BotState
  lastBlockNumber: number
  lastPipelineMs:  number
  pipelineStages:  Record<string, number>

  // System
  nodeConnected:    boolean
  mempoolLive:      boolean
  revmReady:        boolean
  contractPaused:   boolean
  gasBudgetUsedPct: number
  chainHaltAlert:   boolean

  // Spreads
  spreads: Record<string, PairSpread>

  // Trades
  trades:      TradeLogEntry[]
  totalProfit: number
  tradeCount:  number
  revertCount: number

  // Chart data (per pair)
  chartData: Record<string, ChartPoint[]>

  // Actions
  setWsConnected:    (v: boolean) => void
  handleBlockUpdate: (msg: BlockUpdate) => void
  handleSpread:      (msg: SpreadUpdate) => void
  handleTrade:       (msg: TradeResult) => void
  handleStatus:      (msg: SystemStatus) => void
}

export const useBotStore = create<BotStore>((set, get) => ({
  wsConnected:      false,
  botState:         'connecting',
  lastBlockNumber:  0,
  lastPipelineMs:   0,
  pipelineStages:   {},
  nodeConnected:    false,
  mempoolLive:      false,
  revmReady:        false,
  contractPaused:   false,
  gasBudgetUsedPct: 0,
  chainHaltAlert:   false,
  spreads:          {},
  trades:           [],
  totalProfit:      0,
  tradeCount:       0,
  revertCount:      0,
  chartData:        {},

  setWsConnected: (v) => set({ wsConnected: v, botState: v ? 'running' : 'connecting' }),

  handleBlockUpdate: (msg) => set({
    lastBlockNumber: msg.blockNumber,
    lastPipelineMs:  msg.pipelineMs,
    pipelineStages:  msg.stages,
  }),

  handleSpread: (msg) => {
    const prev = get()
    const now  = Date.now()
    const spread: PairSpread = {
      pair:            msg.pair,
      spreadBps:       msg.spreadBps,
      buyDex:          msg.buyDex,
      sellDex:         msg.sellDex,
      status:          msg.status,
      estimatedProfit: msg.estimatedProfit,
      flashSource:     msg.flashSource,
      flashDepth:      msg.flashDepth,
      updatedAt:       now,
    }

    // Update chart data for this pair
    const prevChart = prev.chartData[msg.pair] ?? []
    const newPoint: ChartPoint = {
      time:      new Date(now).toLocaleTimeString(),
      spreadBps: msg.spreadBps,
      profit:    msg.estimatedProfit ?? 0,
    }
    const newChart = [...prevChart, newPoint].slice(-MAX_CHART_POINTS)

    set({
      spreads:   { ...prev.spreads, [msg.pair]: spread },
      chartData: { ...prev.chartData, [msg.pair]: newChart },
    })
  },

  handleTrade: (msg) => {
    const prev = get()
    const entry: TradeLogEntry = {
      ...msg,
      id: `${msg.txHash}-${msg.timestamp}`,
    }

    const profit = msg.netProfit ?? 0
    set({
      trades:      [entry, ...prev.trades].slice(0, MAX_TRADE_LOG),
      totalProfit: prev.totalProfit + profit,
      tradeCount:  prev.tradeCount  + 1,
      revertCount: msg.status === 'reverted' ? prev.revertCount + 1 : prev.revertCount,
    })
  },

  handleStatus: (msg) => set({
    botState:         msg.botState,
    nodeConnected:    msg.nodeConnected,
    mempoolLive:      msg.mempoolLive,
    revmReady:        msg.revmReady,
    contractPaused:   msg.contractPaused,
    gasBudgetUsedPct: msg.gasBudgetUsedPct,
    chainHaltAlert:   msg.chainHaltAlert,
  }),
}))

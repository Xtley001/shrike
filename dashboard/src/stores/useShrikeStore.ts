// useShrikeStore.ts — Audit fix §25
// Renamed from botStore.ts + added selectedPair, sessionPnl, winCount (spec §27.2)
import { create } from 'zustand'
import { persist } from 'zustand/middleware'
import type {
  BotState, PairSpread, TradeLogEntry, SystemStatus,
  BlockUpdate, SpreadUpdate, TradeResult, ChartPoint
} from '../types/ws'

const MAX_TRADE_LOG    = 200
const MAX_CHART_POINTS = 120

interface ShrikeStore {
  // Connection
  wsConnected:     boolean
  botState:        BotState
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
  spreads:      Record<string, PairSpread>
  selectedPair: string | null   // Audit §25: needed by PairSidebar
  selectPair:   (pair: string | null) => void

  // Trades
  trades:      TradeLogEntry[]
  totalProfit: number
  sessionPnl:  number    // Audit §25: needed by StatRow
  winCount:    number    // Audit §25: needed by StatRow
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

export const useShrikeStore = create<ShrikeStore>()(
  persist(
    (set) => ({
      wsConnected:     false,
      botState:        'connecting',
      lastBlockNumber: 0,
      lastPipelineMs:  0,
      pipelineStages:  {},
      nodeConnected:   false,
      mempoolLive:     false,
      revmReady:       false,
      contractPaused:  false,
      gasBudgetUsedPct: 0,
      chainHaltAlert:  false,
      spreads:         {},
      selectedPair:    null,
      selectPair:      (pair) => set({ selectedPair: pair }),
      trades:          [],
      totalProfit:     0,
      sessionPnl:      0,
      winCount:        0,
      tradeCount:      0,
      revertCount:     0,
      chartData:       {},

      setWsConnected: (v) => set({ wsConnected: v }),

      handleBlockUpdate: (msg) =>
        set({
          lastBlockNumber: msg.blockNumber,
          lastPipelineMs:  msg.pipelineMs,
          pipelineStages:  msg.stages,
        }),

      handleSpread: (msg) =>
        set((state) => ({
          spreads: {
            ...state.spreads,
            [msg.pair]: {
              pair:             msg.pair,
              spreadBps:        msg.spreadBps,
              buyDex:           msg.buyDex,
              sellDex:          msg.sellDex,
              status:           msg.status,
              estimatedProfit:  msg.estimatedProfit,
              flashSource:      msg.flashSource,
              flashDepth:       msg.flashDepth,
              updatedAt:        Date.now(),
            },
          },
          chartData: {
            ...state.chartData,
            [msg.pair]: [
              ...(state.chartData[msg.pair] ?? []).slice(-(MAX_CHART_POINTS - 1)),
              {
                block:       state.lastBlockNumber,
                spreadBps:   msg.spreadBps,
                profit:      msg.estimatedProfit ?? 0,
                timestamp:   Date.now(),
              },
            ],
          },
        })),

      handleTrade: (msg) =>
        set((state) => {
          const profit    = msg.netProfit ?? 0
          const isWin     = (msg.netProfit ?? 0) > 0
          const newTrades = [
            { ...msg, id: `${msg.txHash}-${Date.now()}` },
            ...state.trades,
          ].slice(0, MAX_TRADE_LOG)
          return {
            trades:      newTrades,
            totalProfit: state.totalProfit + profit,
            sessionPnl:  state.sessionPnl  + profit,
            winCount:    state.winCount    + (isWin ? 1 : 0),
            tradeCount:  state.tradeCount  + 1,
            revertCount: state.revertCount + (msg.status === 'Reverted' ? 1 : 0),
          }
        }),

      handleStatus: (msg) =>
        set({
          botState:        msg.botState as BotState,
          nodeConnected:   msg.nodeConnected,
          mempoolLive:     msg.mempoolLive,
          revmReady:       msg.revmReady,
          contractPaused:  msg.contractPaused,
          gasBudgetUsedPct: msg.gasBudgetUsedPct,
          chainHaltAlert:  msg.chainHaltAlert,
        }),
    }),
    {
      name: 'shrike-store',
      partialize: (state) => ({
        selectedPair: state.selectedPair,
        sessionPnl:   state.sessionPnl,
        winCount:     state.winCount,
      }),
    }
  )
)

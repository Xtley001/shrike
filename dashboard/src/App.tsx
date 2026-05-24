import { WsProvider }         from './providers/WsProvider'
import { Header }            from './components/Header'
import { StatRow }           from './components/StatRow'
import { PairSidebar }       from './components/PairSidebar'
import { PipelineFlow }      from './components/PipelineFlow'
import { LatencyGrid }       from './components/LatencyGrid'
import { OpportunityTable }  from './components/OpportunityTable'
import { SpreadHeatmap }     from './components/SpreadHeatmap'
import { FlashSources }      from './components/FlashSources'
import { RiskMonitor }       from './components/RiskMonitor'
import { PnlChart }          from './components/PnlChart'
import { TradeLog }          from './components/TradeLog'
import { QuickActions }      from './components/QuickActions'
import './index.css'

export default function App() {
  return (
    <WsProvider>
      <div className="app-shell">
        <Header />
        <StatRow />
        <div style={{ display: 'flex', flex: 1, overflow: 'hidden' }}>
          <PairSidebar />
          <main className="dashboard-grid">
            <section className="col-left">
              <PipelineFlow />
              <LatencyGrid />
              <FlashSources />
              <QuickActions />
            </section>
            <section className="col-mid">
              <OpportunityTable />
              <SpreadHeatmap />
              <PnlChart />
            </section>
            <section className="col-right">
              <RiskMonitor />
              <TradeLog />
            </section>
        </main>
      </div>
    </WsProvider>
  )
}

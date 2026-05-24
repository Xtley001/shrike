use serde::Serialize;
use std::collections::HashMap;

/// Sent every block (every 2 seconds)
#[derive(Serialize, Clone)]
#[serde(tag = "type", rename = "block")]
pub struct BlockUpdate {
    #[serde(rename = "blockNumber")]
    pub block_number: u64,
    pub timestamp:    u128,
    #[serde(rename = "pipelineMs")]
    pub pipeline_ms:  u64,
    pub stages:       HashMap<String, u64>,
}

/// Sent when a pair's spread changes materially (>0.05% delta)
#[derive(Serialize, Clone)]
#[serde(tag = "type", rename = "spread")]
pub struct SpreadUpdate {
    pub pair:      String,
    #[serde(rename = "spreadBps")]
    pub spread_bps: u64,
    #[serde(rename = "buyDex")]
    pub buy_dex:   String,
    #[serde(rename = "sellDex")]
    pub sell_dex:  String,
    pub status:    String,
    #[serde(rename = "estimatedProfit")]
    pub estimated_profit: Option<f64>,
    #[serde(rename = "flashSource")]
    pub flash_source: Option<String>,
    #[serde(rename = "flashDepth")]
    pub flash_depth: f64,
}

/// Sent on every trade execution attempt
#[derive(Serialize, Clone)]
#[serde(tag = "type", rename = "trade")]
pub struct TradeResult {
    pub timestamp: u128,
    pub pair:      String,
    pub status:    String,
    #[serde(rename = "netProfit")]
    pub net_profit: Option<f64>,
    #[serde(rename = "txHash")]
    pub tx_hash:   String,
    #[serde(rename = "gasUsed")]
    pub gas_used:  u64,
    #[serde(rename = "latencyMs")]
    pub latency_ms: u64,
}

/// Sent every 10 seconds
#[derive(Serialize, Clone)]
#[serde(tag = "type", rename = "status")]
pub struct SystemStatus {
    #[serde(rename = "botState")]
    pub bot_state:      String,
    #[serde(rename = "nodeConnected")]
    pub node_connected: bool,
    #[serde(rename = "mempoolLive")]
    pub mempool_live:   bool,
    #[serde(rename = "revmReady")]
    pub revm_ready:     bool,
    #[serde(rename = "contractPaused")]
    pub contract_paused: bool,
    #[serde(rename = "gasBudgetUsedPct")]
    pub gas_budget_used_pct: f64,
    #[serde(rename = "chainHaltAlert")]
    pub chain_halt_alert: bool,
}

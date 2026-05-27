use alloy::primitives::{Address, U256};
use serde::{Deserialize, Serialize};

/// Flash capital sources (Grey Paper §4)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashSource {
    HoneyUsdc,   // 0.05% — default
    HoneyWeth,   // 0.30% — ETH arb fallback
    WbtcHoney,   // 0.30% — BTC arbs only
}

impl FlashSource {
    pub fn fee_bps(&self) -> u64 {
        match self {
            FlashSource::HoneyUsdc => 5,
            FlashSource::HoneyWeth => 30,
            FlashSource::WbtcHoney => 30,
        }
    }

    pub fn trigger_threshold_bps(&self) -> u64 {
        match self {
            FlashSource::HoneyUsdc => 65,
            FlashSource::HoneyWeth => 90,
            FlashSource::WbtcHoney => 100,
        }
    }

    pub fn break_even_bps(&self) -> u64 {
        match self {
            FlashSource::HoneyUsdc => 55,
            FlashSource::HoneyWeth => 80,
            FlashSource::WbtcHoney => 85,
        }
    }
}

/// Which DEX a pool belongs to
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Dex {
    KodiakV2,
    KodiakV3,
    WooFi,
    BrownFi,
    Bex,
}

/// A specific pool on a specific DEX
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pool {
    pub address: Address,
    pub dex:     Dex,
    pub fee_bps: u64,
    pub token0:  Address,
    pub token1:  Address,
}

/// A monitored arbitrage pair (Grey Paper §7)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArbPair {
    pub name:           String,
    pub tier:           u8,
    pub buy_pool:       Pool,
    pub sell_pool:      Pool,
    pub flash_source:   FlashSource,
    pub min_spread_bps: u64,
    pub max_size_usd:   Option<u64>,
}

/// A 3-hop route using 3 pools from the existing 10-pair universe.
/// Only valid when all 3 pools are already being monitored.
/// Improvement §3.4 — Same-Block Multi-Hop Arb.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreeHopRoute {
    pub name:         String,
    pub pool_a:       Pool,   // first swap
    pub pool_b:       Pool,   // second swap
    pub pool_c:       Pool,   // third swap (returns to start token)
    pub flash_source: FlashSource,
    pub tier:         u8,
}

/// Result of one binary-search sizing run
#[derive(Debug, Clone)]
pub struct SizeResult {
    pub optimal_input:    U256,
    pub estimated_profit: U256,
    pub flash_source:     FlashSource,
    /// Finding #11: expected output of the buy leg — used to derive per-leg
    /// slippage floor in calldata. Set to optimal_input if unknown.
    pub expected_buy_out:  U256,
    /// Finding #11: expected output of the sell leg (= estimated buy_out + profit).
    pub expected_sell_out: U256,
}

/// Live pool state as maintained in DashMap
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolState {
    pub sqrt_price_x96:   U256,
    pub tick:             i32,
    pub liquidity:        u128,
    pub fee:              u32,
    pub updated_at_block: u64,
}

/// A detected arbitrage opportunity
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Opportunity {
    pub pair:             String,
    pub spread_bps:       u64,
    pub buy_dex:          Dex,
    pub sell_dex:         Dex,
    pub flash_source:     FlashSource,
    pub flash_depth_usd:  f64,
    pub estimated_profit: Option<U256>,
    pub status:           OpportunityStatus,
    pub detected_at_ms:   u128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpportunityStatus {
    Firing,
    Simulating,
    Watching,
    BelowMin,
}

/// Result of a trade execution attempt
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeResult {
    pub pair:       String,
    pub status:     TradeStatus,
    pub net_profit: Option<U256>,
    pub tx_hash:    String,
    pub gas_used:   u64,
    pub latency_ms: u64,
    pub timestamp:  u128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeStatus {
    Confirmed,
    Reverted,
}

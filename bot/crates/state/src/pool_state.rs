use alloy::primitives::{Address, U256};
use dashmap::DashMap;
use once_cell::sync::Lazy;
use core_types::types::PoolState;
use std::time::{SystemTime, UNIX_EPOCH};

/// Global concurrent pool state store.
/// Written by the block handler; read by spread detectors.
/// DashMap provides lock-free concurrent reads.
pub static POOL_STATE: Lazy<DashMap<Address, PoolState>> = Lazy::new(DashMap::new);

pub fn update_pool_state(pool: Address, state: PoolState) {
    POOL_STATE.insert(pool, state);
}

pub fn get_pool_state(pool: &Address) -> Option<PoolState> {
    POOL_STATE.get(pool).map(|s| s.clone())
}

pub fn is_stale(pool: &Address, current_block: u64, max_lag_blocks: u64) -> bool {
    match POOL_STATE.get(pool) {
        Some(state) => current_block.saturating_sub(state.updated_at_block) > max_lag_blocks,
        None => true,
    }
}

/// Compute spot price from slot0 sqrtPriceX96
/// price = (sqrtPriceX96 / 2^96)^2
pub fn sqrt_price_x96_to_price(sqrt_price_x96: U256) -> f64 {
    let q96 = U256::from(1u128 << 96);
    let numerator = sqrt_price_x96 * sqrt_price_x96;
    let denominator = q96 * q96;
    // Convert to f64 for price comparison
    // Only used for spread detection; all sizing uses U256 arithmetic
    let n: u128 = (numerator >> 128).try_into().unwrap_or(u128::MAX);
    let d: u128 = (denominator >> 128).try_into().unwrap_or(u128::MAX);
    if d == 0 { return 0.0; }
    n as f64 / d as f64
}

pub fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

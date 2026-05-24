// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Kodiak V3 Pool State Feed
// ─────────────────────────────────────────────────────────────────────────────

use alloy::{
    primitives::{Address, U256},
    providers::Provider,
    sol,
};
use dashmap::DashMap;
use eyre::Result;
use tracing::trace;

use core_types::types::PoolState;

sol! {
    interface IUniV3Pool {
        function slot0() external view returns (
            uint160 sqrtPriceX96,
            int24   tick,
            uint16  observationIndex,
            uint16  observationCardinality,
            uint16  observationCardinalityNext,
            uint8   feeProtocol,
            bool    unlocked
        );
        function liquidity() external view returns (uint128);
        function fee() external view returns (uint24);
        function token0() external view returns (address);
        function token1() external view returns (address);
    }
}

/// Fetch and cache state for one V3 pool.
pub async fn refresh_pool<P: Provider + Clone>(
    provider:    &P,
    pool_addr:   Address,
    block_number: u64,
    state_cache: &DashMap<Address, PoolState>,
) -> Result<()> {
    let pool = IUniV3Pool::new(pool_addr, provider.clone());

    let (s0, lq, fee_) = tokio::try_join!(
        pool.slot0().call(),
        pool.liquidity().call(),
        pool.fee().call(),
    )?;

    let state = PoolState {
        sqrt_price_x96:   U256::from(s0.sqrtPriceX96.to::<u128>()),
        tick:             s0.tick,
        liquidity:        lq._0,
        fee:              fee_._0,
        updated_at_block: block_number,
    };

    trace!(pool = %pool_addr, tick = state.tick, "Pool state updated");
    state_cache.insert(pool_addr, state);
    Ok(())
}

/// Refresh all pools in parallel using tokio::join_all.
/// This is faster than sequential calls and avoids multicall encoding complexity.
pub async fn refresh_all_pools<P: Provider + Clone>(
    provider:     &P,
    pool_addrs:   &[Address],
    block_number: u64,
    state_cache:  &DashMap<Address, PoolState>,
) -> Vec<eyre::Result<()>> {
    let futures: Vec<_> = pool_addrs
        .iter()
        .map(|&addr| refresh_pool(provider, addr, block_number, state_cache))
        .collect();

    futures::future::join_all(futures).await
}

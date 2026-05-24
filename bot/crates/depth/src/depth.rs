use alloy::primitives::{Address, U256};
use alloy::providers::Provider;
use eyre::Result;
use core_types::types::FlashSource;
use core_types::constants::Addresses;
use tracing::debug;

// Re-use the V3 pool ABI from the feeds crate
use feeds::kodiak_v3::IUniV3Pool;

/// Compute how much token_in can be swapped before exhausting the active tick.
/// This is the hard ceiling for flash swap sizing.
/// See Grey Paper Section 4.5 and Equation in Section 5.2.
pub async fn live_one_sided_depth(
    provider: &impl Provider,
    pool: Address,
    token_in: Address,
) -> Result<U256> {
    let pool_contract = IUniV3Pool::new(pool, provider);

    let (slot0_result, liquidity, token0) = tokio::try_join!(
        pool_contract.slot0().call(),
        pool_contract.liquidity().call(),
        pool_contract.token0().call(),
    )?;

    let sqrt_price_x96   = U256::from(slot0_result.sqrtPriceX96.to::<u128>());
    let active_liquidity = U256::from(liquidity._0);
    let is_token0        = token_in == token0._0;

    let depth = compute_one_sided_depth(active_liquidity, sqrt_price_x96, is_token0)?;

    debug!(
        pool = ?pool,
        depth = ?depth,
        is_token0,
        "Live depth queried"
    );

    Ok(depth)
}

/// Derived from UniV3 concentrated liquidity math.
/// For token0 (x): depth = L * Q96 / sqrtP    (how much token0 the pool can provide)
/// For token1 (y): depth = L * sqrtP / Q96    (how much token1 the pool can provide)
fn compute_one_sided_depth(
    liquidity: U256,
    sqrt_price_x96: U256,
    is_token0: bool,
) -> Result<U256> {
    let q96 = U256::from(1u128 << 96);

    if sqrt_price_x96.is_zero() {
        return Err(eyre::eyre!("Pool has zero sqrtPriceX96"));
    }

    if is_token0 {
        // Amount of token0 = L * Q96 / sqrtP
        let depth = liquidity
            .checked_mul(q96)
            .ok_or_else(|| eyre::eyre!("Overflow in depth calc"))?
            .checked_div(sqrt_price_x96)
            .ok_or_else(|| eyre::eyre!("Division by zero in depth calc"))?;
        Ok(depth)
    } else {
        // Amount of token1 = L * sqrtP / Q96
        let depth = liquidity
            .checked_mul(sqrt_price_x96)
            .ok_or_else(|| eyre::eyre!("Overflow in depth calc"))?
            .checked_div(q96)
            .ok_or_else(|| eyre::eyre!("Division by zero in depth calc"))?;
        Ok(depth)
    }
}

/// Return live one-sided depth (in flash token) for each flash source pool.
/// This is the HONEY side of the pool — what can actually be borrowed.
pub async fn flash_source_depth(
    provider: &impl Provider,
    source: FlashSource,
    addrs: &Addresses,
) -> Result<U256> {
    let (pool, token) = match source {
        FlashSource::HoneyUsdc => (addrs.honey_usdc_pool, addrs.honey_token),
        FlashSource::HoneyWeth => (addrs.honey_weth_pool, addrs.honey_token),
        FlashSource::WbtcHoney => (addrs.wbtc_honey_pool, addrs.honey_token),
    };
    live_one_sided_depth(provider, pool, token).await
}

use alloy::primitives::{Address, U256};
use alloy::providers::Provider;
use alloy::sol;
use core_types::types::PoolState;
use tracing::trace;

sol! {
    #[allow(missing_docs)]
    #[sol(rpc)]
    interface IKodiakV2Pair {
        function getReserves() external view returns (
            uint112 reserve0,
            uint112 reserve1,
            uint32  blockTimestampLast
        );
        function token0() external view returns (address);
        function token1() external view returns (address);
    }
}

/// Update a Kodiak V2 pool state using reserve0/reserve1.
/// Encodes price as sqrtPriceX96 for compatibility with spread detection.
/// sqrtPriceX96 = sqrt(r1/r0) * 2^96
pub async fn update_v2_pool_state(
    provider: &impl Provider,
    pool_address: Address,
    current_block: u64,
) -> eyre::Result<PoolState> {
    let pair = IKodiakV2Pair::new(pool_address, provider);

    let reserves = pair.getReserves().call().await?;

    let r0 = U256::from(reserves.reserve0);
    let r1 = U256::from(reserves.reserve1);

    // Compute correct sqrtPriceX96 = sqrt(r1/r0) * 2^96
    // = sqrt(r1 * 2^192 / r0)
    // Use f64 to avoid overflow while preserving accuracy for spread detection
    let sqrt_price_x96 = if !r0.is_zero() && !r1.is_zero() {
        let r0_f = r0.to::<u128>() as f64;
        let r1_f = r1.to::<u128>() as f64;
        let q96: f64 = 2f64.powi(96);
        let sqrt_ratio = (r1_f / r0_f).sqrt() * q96;
        U256::from(sqrt_ratio as u128)
    } else {
        U256::ZERO
    };

    let state = PoolState {
        sqrt_price_x96,
        tick:             0, // not used for V2 pools
        liquidity:        0,
        fee:              30, // 0.30% V2 default
        updated_at_block: current_block,
    };

    trace!(pool = ?pool_address, "V2 pool state updated");
    Ok(state)
}

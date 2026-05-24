use alloy::primitives::{Address, U256};
use alloy::providers::Provider;
use alloy::sol;
use core_types::types::PoolState;
use tracing::trace;

sol! {
    #[allow(missing_docs)]
    #[sol(rpc)]
    interface IWooPP {
        /// Returns the current oracle price for a base token vs USDC/HONEY
        function tryQuery(
            address fromToken,
            address toToken,
            uint256 fromAmount
        ) external view returns (uint256 toAmount);
    }
}

/// Update WOOFi pool state by querying oracle price.
/// WOOFi uses an off-chain oracle; this reads the on-chain price state.
/// See Grey Paper Section 3.2 for WOOFi oracle lag mechanics.
///
/// IMPORTANT: WOOFi `tryQuery` returns a plain token ratio, NOT a sqrtPriceX96.
/// We compute the correct sqrtPriceX96 = sqrt(toAmount / fromAmount) * 2^96
/// using f64 to avoid overflow. This is accurate enough for spread detection;
/// actual sizing uses the on-chain quoter.
pub async fn update_woofi_pool_state(
    provider: &impl Provider,
    woofi_pp: Address,
    base_token: Address,
    quote_token: Address,
    current_block: u64,
) -> eyre::Result<PoolState> {
    let pp = IWooPP::new(woofi_pp, provider);

    // Query 1 USDC (6 decimals) → HONEY to get price ratio
    let one_usdc = U256::from(1_000_000u64);
    let to_amount = pp.tryQuery(base_token, quote_token, one_usdc).call().await?;

    // Correct sqrtPriceX96: sqrt(toAmount / fromAmount) * 2^96
    // toAmount is in toToken decimals, fromAmount in fromToken decimals.
    // We keep the ratio in raw wei units (consistent with V3 pools).
    let sqrt_price_x96 = if !to_amount._0.is_zero() {
        let to_f  = to_amount._0.to::<u128>() as f64;
        let from_f = one_usdc.to::<u128>() as f64;
        let q96: f64 = 2f64.powi(96);
        let sqrt_ratio = (to_f / from_f).sqrt() * q96;
        U256::from(sqrt_ratio as u128)
    } else {
        U256::ZERO
    };

    let state = PoolState {
        sqrt_price_x96,
        tick:             0,
        liquidity:        0,
        fee:              10, // ~0.10% WOOFi effective fee
        updated_at_block: current_block,
    };

    trace!(pool = ?woofi_pp, base_token = ?base_token, "WOOFi pool state updated");
    Ok(state)
}

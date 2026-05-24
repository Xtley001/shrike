// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Kodiak V3 On-Chain Quoter
// Uses alloy to call quoteExactInputSingle on-chain (local node, <1ms).
// ─────────────────────────────────────────────────────────────────────────────

use alloy::{
    primitives::{Address, U256},
    providers::Provider,
    sol,
};
use eyre::Result;
use tracing::instrument;

sol! {
    #[allow(missing_docs)]
    interface IQuoterV2 {
        struct QuoteExactInputSingleParams {
            address tokenIn;
            address tokenOut;
            uint256 amountIn;
            uint24  fee;
            uint160 sqrtPriceLimitX96;
        }

        function quoteExactInputSingle(QuoteExactInputSingleParams memory params)
            external
            returns (
                uint256 amountOut,
                uint160 sqrtPriceX96After,
                uint32  initializedTicksCrossed,
                uint256 gasEstimate
            );
    }
}

#[derive(Debug, Clone)]
pub struct QuoteResult {
    pub amount_out:             U256,
    pub sqrt_price_x96_after:   U256,
    pub gas_estimate:           u64,
}

/// Quote a single V3 hop using the deployed QuoterV2 contract.
/// This is a `eth_call` — no gas, no state change.
#[instrument(skip(provider))]
pub async fn quote_exact_input_single<P: Provider + Clone>(
    provider:    &P,
    quoter:      Address,
    token_in:    Address,
    token_out:   Address,
    fee:         u32,
    amount_in:   U256,
) -> Result<QuoteResult> {
    let quoter_contract = IQuoterV2::new(quoter, provider.clone());

    let params = IQuoterV2::QuoteExactInputSingleParams {
        tokenIn:            token_in,
        tokenOut:           token_out,
        amountIn:           amount_in,
        fee:                fee as u32,
        sqrtPriceLimitX96:  U256::ZERO.into(), // no price limit
    };

    let result = quoter_contract
        .quoteExactInputSingle(params)
        .call()
        .await?;

    Ok(QuoteResult {
        amount_out:           result.amountOut,
        sqrt_price_x96_after: U256::from(result.sqrtPriceX96After.to::<u128>()),
        gas_estimate:         result.gasEstimate.to::<u64>(),
    })
}

/// Quote a 3-hop path: A→B→C
/// Returns the final amount out and cumulative gas estimate.
pub async fn quote_three_hop<P: Provider + Clone>(
    provider:    &P,
    quoter:      Address,
    token_a:     Address,
    token_b:     Address,
    token_c:     Address,
    token_d:     Address, // final output (= token_a for circular arb)
    fee_ab:      u32,
    fee_bc:      u32,
    fee_cd:      u32,
    amount_in:   U256,
) -> Result<QuoteResult> {
    // Hop 1: A → B
    let hop1 = quote_exact_input_single(
        provider, quoter, token_a, token_b, fee_ab, amount_in,
    ).await?;

    // Hop 2: B → C
    let hop2 = quote_exact_input_single(
        provider, quoter, token_b, token_c, fee_bc, hop1.amount_out,
    ).await?;

    // Hop 3: C → D (=A for circular)
    let hop3 = quote_exact_input_single(
        provider, quoter, token_c, token_d, fee_cd, hop2.amount_out,
    ).await?;

    Ok(QuoteResult {
        amount_out:           hop3.amount_out,
        sqrt_price_x96_after: hop3.sqrt_price_x96_after,
        gas_estimate:         hop1.gas_estimate + hop2.gas_estimate + hop3.gas_estimate,
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// §2.2 — KodiakV2 Quoter using getAmountOut() view function
// V2 pairs (BERA/USDC Tier 2, WETH/USDC Tier 2) were previously left with
// the binary-search estimate only. This binds the real getAmountOut math.
// ─────────────────────────────────────────────────────────────────────────────

sol! {
    #[allow(missing_docs)]
    interface IKodiakV2Pair {
        function getReserves() external view returns (
            uint112 reserve0,
            uint112 reserve1,
            uint32  blockTimestampLast
        );
        function token0() external view returns (address);
    }
}

/// Quote an exact-input swap on a KodiakV2 pair using the same invariant
/// math as the Uniswap V2 router's `getAmountOut`:
///   amountOut = (amountIn * 997 * reserveOut) / (reserveIn * 1000 + amountIn * 997)
/// (fee hard-coded to 0.3%; override with `fee_bps` param for non-standard pairs)
#[instrument(skip(provider))]
pub async fn quote_exact_input_v2<P: Provider + Clone>(
    provider:  &P,
    pair:      Address,
    token_in:  Address,
    amount_in: U256,
    fee_bps:   u64, // e.g. 30 for 0.3%
) -> Result<QuoteResult> {
    let contract = IKodiakV2Pair::new(pair, provider.clone());

    let reserves = contract.getReserves().call().await?;
    let token0   = contract.token0().call().await?;

    let (reserve_in, reserve_out) = if token_in == token0._0 {
        (U256::from(reserves.reserve0), U256::from(reserves.reserve1))
    } else {
        (U256::from(reserves.reserve1), U256::from(reserves.reserve0))
    };

    if reserve_in.is_zero() || reserve_out.is_zero() {
        return Err(eyre::eyre!("V2 pair has zero reserves"));
    }

    // Standard Uniswap V2 fee math: fee_bps out of 10_000
    // amount_in_with_fee = amount_in * (10_000 - fee_bps)
    // amount_out = (amount_in_with_fee * reserve_out) / (reserve_in * 10_000 + amount_in_with_fee)
    let fee_multiplier    = U256::from(10_000u64 - fee_bps);
    let fee_denominator   = U256::from(10_000u64);
    let amount_in_with_fee = amount_in * fee_multiplier;
    let numerator          = amount_in_with_fee * reserve_out;
    let denominator        = reserve_in * fee_denominator + amount_in_with_fee;
    let amount_out         = numerator / denominator;

    Ok(QuoteResult {
        amount_out,
        sqrt_price_x96_after: U256::ZERO, // V2 does not use sqrtPrice
        gas_estimate: 50_000,              // V2 swap is ~50k gas
    })
}

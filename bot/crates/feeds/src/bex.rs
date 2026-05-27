// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — BEX Pool State Feed
//
// Finding #4: BEX is a Balancer V2 weighted pool AMM — it has NO getReserves().
// Pool state must be queried through the Balancer Vault using getPoolTokens().
//
// Grey Paper §2: "BEX — Weighted pool AMM (Balancer V2 fork)"
// ─────────────────────────────────────────────────────────────────────────────

use alloy::primitives::{Address, FixedBytes, U256};
use alloy::providers::Provider;
use alloy::sol;
use core_types::types::PoolState;
use tracing::trace;

/// BEX_VAULT_ADDRESS — Balancer V2 Vault on Berachain mainnet.
/// Operator must set BEX_VAULT env var; this constant is a fallback sentinel
/// that will fail on-chain (zero address) to make misconfiguration visible.
pub const BEX_VAULT_SENTINEL: Address = Address::ZERO;

sol! {
    #[allow(missing_docs)]
    #[sol(rpc)]
    interface IBalancerVaultQuery {
        /// Returns the registered tokens and their balances for a given poolId.
        /// balances[i] corresponds to tokens[i].
        function getPoolTokens(bytes32 poolId)
            external
            view
            returns (
                address[] tokens,
                uint256[] balances,
                uint256   lastChangeBlock
            );
    }
}

/// Update BEX pool state by querying the Balancer Vault's getPoolTokens().
///
/// `pool_id` is the Balancer pool ID (bytes32). The `pool_address` param
/// is treated as carrying the pool ID packed into the upper 20 bytes —
/// the caller encodes it as: `bytes32(bytes20(poolId)) >> 96`.
/// Vault address is read from the `BEX_VAULT` env var at call time.
///
/// The returned PoolState uses sqrtPriceX96 = sqrt(balance1/balance0) * 2^96,
/// which is compatible with the V3-style price representation used in spread
/// calculations throughout the rest of the bot.
pub async fn update_bex_pool_state(
    provider:      &impl Provider,
    pool_id:       FixedBytes<32>,
    token0:        Address,
    token1:        Address,
    vault_address: Address,
    current_block: u64,
) -> eyre::Result<PoolState> {
    if vault_address.is_zero() {
        return Err(eyre::eyre!(
            "BEX vault address is zero — set BEX_VAULT env var to the Balancer V2 Vault address"
        ));
    }

    let vault = IBalancerVaultQuery::new(vault_address, provider);
    let result = vault.getPoolTokens(pool_id).call().await?;

    // Find the balances for token0 and token1 in the returned token array
    let tokens   = result.tokens;
    let balances = result.balances;

    let mut balance0 = U256::ZERO;
    let mut balance1 = U256::ZERO;

    for (i, token) in tokens.iter().enumerate() {
        if *token == token0 {
            balance0 = balances[i];
        } else if *token == token1 {
            balance1 = balances[i];
        }
    }

    if balance0.is_zero() || balance1.is_zero() {
        return Err(eyre::eyre!(
            "BEX getPoolTokens: token0={token0} or token1={token1} not found in pool, \
             or balance is zero — check pool ID and vault address"
        ));
    }

    // sqrtPriceX96 = sqrt(balance1 / balance0) * 2^96
    let sqrt_price_x96 = {
        let b0_f = balance0.to::<u128>() as f64;
        let b1_f = balance1.to::<u128>() as f64;
        let q96: f64 = 2f64.powi(96);
        let sqrt_ratio = (b1_f / b0_f).sqrt() * q96;
        U256::from(sqrt_ratio as u128)
    };

    // Liquidity proxy: geometric mean of balances (same unit, gives a
    // reasonable depth estimate for spread calculations)
    let liquidity_proxy = {
        let b0_f = balance0.to::<u128>() as f64;
        let b1_f = balance1.to::<u128>() as f64;
        (b0_f * b1_f).sqrt() as u128
    };

    let state = PoolState {
        sqrt_price_x96,
        tick:             0,
        liquidity:        liquidity_proxy,
        fee:              30,   // BEX default swap fee — 0.30% (confirm from pool config)
        updated_at_block: current_block,
    };

    trace!(
        pool_id = ?pool_id,
        balance0 = %balance0,
        balance1 = %balance1,
        "BEX pool state updated via Vault"
    );
    Ok(state)
}

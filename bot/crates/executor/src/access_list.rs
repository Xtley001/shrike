// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — EIP-2930 Access List Generation (§4.2)
//
// Cold storage slot reads cost 2 100 gas. Pre-declared warm reads cost 100.
// For a 3-pool arb touching 6–10 slots this saves ~12 000–20 000 gas/tx.
//
// Strategy:
//     representative calldata. Cache the result keyed by pair name.
//     from the PATCH /api/params endpoint.
// ─────────────────────────────────────────────────────────────────────────────

use alloy::{
    primitives::{Address, U256},
    providers::Provider,
    rpc::types::AccessList,
};
use dashmap::DashMap;
use eyre::Result;
use std::sync::Arc;
use tracing::{debug, info, warn};

use core_types::{constants::Addresses, types::ArbPair};
use crate::builder;

/// Thread-safe cache: pair name → pre-computed EIP-2930 access list.
#[derive(Clone, Default)]
pub struct AccessListCache {
    inner: Arc<DashMap<String, AccessList>>,
}

impl AccessListCache {
    pub fn new() -> Self {
        Self { inner: Arc::new(DashMap::new()) }
    }

    /// Retrieve cached access list for a pair. Returns None if not yet built.
    pub fn get(&self, pair_name: &str) -> Option<AccessList> {
        self.inner.get(pair_name).map(|e| e.clone())
    }

    /// Insert or replace an access list for a pair.
    pub fn set(&self, pair_name: String, list: AccessList) {
        self.inner.insert(pair_name, list);
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }
}

/// Build access lists for all pairs at startup (or on demand).
/// Calls `eth_createAccessList` once per pair with a zeroed representative tx.
/// `sender` must be the bot's signing address so touched storage slots are correct.
pub async fn build_access_lists<P: Provider + Clone>(
    provider:    &P,
    pairs:       &[ArbPair],
    addrs:       &Addresses,
    block_ts:    u64,
    cache:       &AccessListCache,
    sender:      Address,
) -> Result<()> {
    info!(pairs = pairs.len(), "Building EIP-2930 access lists for all pairs (§4.2)");

    for pair in pairs {
        // Build representative calldata with zero flash amount — enough to
        // touch the correct storage slots without actually executing.
        // Representative calldata matching the current 14-arg builder signature.
        // Amounts/min-profit are zero — enough to touch the correct storage slots
        // without executing. Token placeholders come from the buy pool.
        let dummy_calldata = builder::build_two_pool_calldata(
            addrs.honey_usdc_pool,      // flash_pool placeholder
            U256::ZERO,                 // flash_amount
            pair.buy_pool.address,
            pair.sell_pool.address,
            &pair.buy_pool.dex,
            &pair.sell_pool.dex,
            pair.buy_pool.fee_bps,
            pair.sell_pool.fee_bps,
            pair.buy_pool.token0,       // flash_token placeholder
            pair.buy_pool.token1,       // mid_token placeholder
            U256::ZERO,                 // min_profit
            block_ts,
            U256::ZERO,                 // expected_buy_out
            U256::ZERO,                 // expected_sell_out
        );

        let tx = alloy::rpc::types::TransactionRequest::default()
            .with_to(addrs.arb_contract)
            .with_input(dummy_calldata)
            .from(sender); // use bot signer address — critical for correct slot coverage

        match provider.create_access_list(tx).await {
            Ok(result) => {
                let slot_count: usize = result.access_list.iter()
                    .map(|i| i.storage_keys.len())
                    .sum();
                debug!(
                    pair       = %pair.name,
                    addresses  = result.access_list.len(),
                    slots      = slot_count,
                    gas_saved  = slot_count * 2_000, // approx
                    "Access list built"
                );
                cache.set(pair.name.clone(), result.access_list);
            }
            Err(e) => {
                warn!(pair = %pair.name, error = %e, "eth_createAccessList failed — tx will use cold slots");
            }
        }
    }

    info!(cached = cache.len(), "Access list build complete");
    Ok(())
}

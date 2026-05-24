// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Pre-submission Simulator
//
// Uses the node's own eth_call + eth_estimateGas endpoints to simulate
// transactions against CURRENT block state.  No shared mutable CacheDB —
// every simulation is a fresh stateless RPC call, safe for concurrent use.
//
// Compared to a local REVM instance, this approach:
//     pre-flight gate that already saves gas on every rejected trade.
// ─────────────────────────────────────────────────────────────────────────────

use alloy::primitives::{Address, Bytes};
use alloy::primitives::U256;
use alloy::providers::Provider;
use alloy::rpc::types::TransactionRequest;
use eyre::Result;
use std::sync::Arc;
use tracing::debug;

pub struct RevmSimulator {
    /// Provider reference — one RPC call per simulation, no shared state.
    pub provider: Arc<dyn Provider + Send + Sync>,
}

impl RevmSimulator {
    pub fn new(provider: Arc<dyn Provider + Send + Sync>) -> Self {
        Self { provider }
    }

    /// Simulate a contract call against current chain state via eth_call +
    /// eth_estimateGas.  Returns (success, output_bytes, gas_used).
    ///
    /// `gas_used` is the estimate returned by the node; the caller should
    /// add a safety margin (15%) before using it as a live tx gas limit.
    ///
    /// If the call would revert, returns (false, revert_reason_bytes, 0).
    pub async fn simulate(
        &self,
        caller: Address,
        to: Address,
        calldata: Bytes,
        gas_limit: u64,
    ) -> Result<(bool, Bytes, u64)> {
        let tx = TransactionRequest::default()
            .from(caller)
            .to(to)
            .input(calldata.clone().into())
            .gas(gas_limit);

        // First: attempt eth_call to check success / revert
        match self.provider.call(tx.clone()).await {
            Ok(output) => {
                // Call succeeded — estimate gas for the live tx limit
                let gas_used = self.provider.estimate_gas(tx).await
                    .unwrap_or(gas_limit * 80 / 100); // 80% fallback estimate
                debug!(gas_used, "Simulation succeeded");
                Ok((true, output, gas_used))
            }
            Err(e) => {
                // Revert or node error — capture reason for logging
                let revert_msg = e.to_string();
                debug!(reason = %revert_msg, "Simulation reverted");
                Ok((false, Bytes::from(revert_msg.into_bytes()), 0))
            }
        }
    }

    /// Estimate gas for a call and add 15% buffer.
    pub async fn estimate_gas_with_buffer(
        &self,
        caller: Address,
        to: Address,
        calldata: Bytes,
    ) -> Result<u64> {
        let tx = TransactionRequest::default()
            .from(caller)
            .to(to)
            .input(calldata.into())
            .gas(5_000_000u64); // generous ceiling for estimation
        let gas = self.provider.estimate_gas(tx).await?;
        Ok(gas * 115 / 100) // +15% buffer
    }
}

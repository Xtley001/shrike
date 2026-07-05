// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Transaction Simulator (C3 rewrite)
//
// Previous versions claimed an "in-process revm" simulator, but the code was
// written against the revm ≤ v3 API + an ethers-rs provider while the workspace
// pins alloy. It never compiled, and `EthersDB` fetched missing state over the
// network on every cache miss anyway — so the "no network round-trip" claim was
// false.
//
// This implementation uses `eth_call` / `eth_estimateGas` against the co-located
// node. On a local node this is ~1–3 ms and — crucially — it is *correct*:
// the node executes the tx against real pending state and reverts exactly as the
// live tx would. `estimate_gas` both validates the call (a revert surfaces as an
// `Err`) and returns the gas the tx will consume.
// ─────────────────────────────────────────────────────────────────────────────

use alloy::network::TransactionBuilder;
use alloy::primitives::{Address, Bytes};
use alloy::providers::Provider;
use alloy::rpc::types::TransactionRequest;
use eyre::{eyre, Result};
use std::sync::Arc;
use tracing::debug;

/// Simulator over a shared, type-erased provider. Non-generic so it can be held
/// as a plain `Arc<RevmSimulator>` and shared across tasks (the trait object is
/// `Send + Sync`).
pub struct RevmSimulator {
    provider: Arc<dyn Provider + Send + Sync>,
}

impl RevmSimulator {
    pub fn new(provider: Arc<dyn Provider + Send + Sync>) -> Self {
        Self { provider }
    }

    /// Simulate a contract call against pending state.
    /// Returns `(success, output_or_revert_bytes, gas_used)`.
    ///
    /// On success `gas_used` is the node-measured gas; callers should add a
    /// buffer before using it as the live tx gas limit. On revert the second
    /// element carries the revert reason as UTF-8 bytes and `gas_used` is 0.
    ///
    /// `_gas_limit` is accepted for call-site compatibility; `eth_estimateGas`
    /// discovers the required gas itself, so we do not cap the estimate.
    pub async fn simulate(
        &self,
        caller: Address,
        to: Address,
        calldata: Bytes,
        _gas_limit: u64,
    ) -> Result<(bool, Bytes, u64)> {
        let tx = TransactionRequest::default()
            .with_from(caller)
            .with_to(to)
            .with_input(calldata);

        match self.provider.estimate_gas(tx).await {
            Ok(gas) => {
                debug!(gas, "eth simulation succeeded");
                Ok((true, Bytes::new(), gas))
            }
            Err(e) => {
                // A reverting call surfaces here; the error text carries the
                // node-decoded revert reason.
                debug!(error = %e, "eth simulation reverted");
                Ok((false, Bytes::from(e.to_string().into_bytes()), 0))
            }
        }
    }

    /// Estimate gas for a call and add a 15% safety buffer.
    /// Propagates errors — callers must handle a would-revert explicitly.
    pub async fn estimate_gas_with_buffer(
        &self,
        caller: Address,
        to: Address,
        calldata: Bytes,
    ) -> Result<u64> {
        let (success, output, gas_used) = self.simulate(caller, to, calldata, 0).await?;
        if !success {
            let reason = String::from_utf8_lossy(&output).to_string();
            return Err(eyre!("Gas estimation failed — call would revert: {reason}"));
        }
        Ok(gas_used * 115 / 100)
    }
}

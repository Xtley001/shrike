// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — In-process EVM Simulator using revm
//
// Grey Paper §12: "Never fire blind. revm runs inside the bot process —
// no network round trip, 1–10ms."
//
// Finding #3: replaced eth_call + eth_estimateGas RPC simulation (5–50ms
// round-trip) with revm CacheDB + EthersDB in-process simulation (1–10ms).
// Finding #3 also: removed `.unwrap_or(gas_limit * 80/100)` fallback —
// gas estimation errors now propagate cleanly.
//
// Concurrent use: CacheDB is not Send, so each simulation call builds its
// own CacheDB from the shared EthersDB backend. This is safe for concurrent
// use from multiple tokio tasks.
// ─────────────────────────────────────────────────────────────────────────────

use alloy::primitives::{Address, Bytes, U256};
use alloy::providers::Provider;
use eyre::{eyre, Result};
use revm::{
    db::{CacheDB, EthersDB},
    primitives::{
        AccountInfo, Bytecode, ExecutionResult, Output,
        TransactTo, TxEnv, B256,
    },
    EVM,
};
use std::sync::Arc;
use tracing::{debug, warn};

pub struct RevmSimulator<P: Provider + Clone + Send + Sync + 'static> {
    /// Shared provider — used to seed EthersDB on each simulation call.
    pub provider: Arc<P>,
}

impl<P: Provider + Clone + Send + Sync + 'static> RevmSimulator<P> {
    pub fn new(provider: Arc<P>) -> Self {
        Self { provider }
    }

    /// Simulate a contract call in-process using revm.
    /// Returns (success, output_bytes, gas_used).
    ///
    /// `gas_used` is the revm-measured gas; callers should add a 15% buffer
    /// before using it as the live tx gas limit.
    ///
    /// If the call would revert, returns (false, revert_reason_bytes, 0).
    /// Gas estimation errors propagate — no silent fallback values.
    pub async fn simulate(
        &self,
        caller: Address,
        to: Address,
        calldata: Bytes,
        gas_limit: u64,
        block_number: u64,
    ) -> Result<(bool, Bytes, u64)> {
        let provider = Arc::clone(&self.provider);

        // Build the in-process EVM — runs entirely in this process, 1–10ms.
        // EthersDB fetches any missing state from the node on first access
        // and caches it locally in CacheDB for the duration of this call.
        let result = tokio::task::spawn_blocking(move || -> Result<(bool, Bytes, u64)> {
            let ethers_db = EthersDB::new(provider, Some(block_number.into()))
                .map_err(|e| eyre!("EthersDB init failed: {e}"))?;
            let mut cache_db = CacheDB::new(ethers_db);

            let mut evm = EVM::new();
            evm.database(&mut cache_db);

            // Configure the transaction
            evm.env.tx = TxEnv {
                caller: caller.into(),
                transact_to: TransactTo::Call(to.into()),
                data: calldata.to_vec().into(),
                gas_limit,
                gas_price: U256::ZERO.into(),
                value: revm::primitives::U256::ZERO,
                ..Default::default()
            };

            let result = evm.transact().map_err(|e| eyre!("revm transact failed: {e}"))?;

            match result.result {
                ExecutionResult::Success { gas_used, output, .. } => {
                    let bytes = match output {
                        Output::Call(b)   => Bytes::from(b.to_vec()),
                        Output::Create(b, _) => Bytes::from(b.to_vec()),
                    };
                    debug!(gas_used, "revm simulation succeeded");
                    Ok((true, bytes, gas_used))
                }
                ExecutionResult::Revert { output, gas_used } => {
                    debug!(gas_used, "revm simulation reverted");
                    Ok((false, Bytes::from(output.to_vec()), 0))
                }
                ExecutionResult::Halt { reason, gas_used } => {
                    warn!(?reason, gas_used, "revm simulation halted");
                    Ok((false, Bytes::from(format!("HALT: {reason:?}").into_bytes()), 0))
                }
            }
        })
        .await??;

        Ok(result)
    }

    /// Estimate gas for a call via revm and add a 15% safety buffer.
    /// Propagates errors — callers must handle failure explicitly.
    pub async fn estimate_gas_with_buffer(
        &self,
        caller: Address,
        to: Address,
        calldata: Bytes,
        block_number: u64,
    ) -> Result<u64> {
        let (success, output, gas_used) = self
            .simulate(caller, to, calldata, 5_000_000, block_number)
            .await?;

        if !success {
            let reason = String::from_utf8_lossy(&output).to_string();
            return Err(eyre!("Gas estimation failed — call would revert: {reason}"));
        }

        Ok(gas_used * 115 / 100) // +15% buffer
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Bundle Submission
//
// §4.1 Multi-block submission: every bundle targets N+1, N+2, AND N+3 in
//      parallel via join_all(). When the spread persists across blocks, one
//      of the three submissions lands without waiting for a full re-scan cycle.
//
// §4.3 Per-builder performance tracking: records inclusion/drop/revert per
//      builder endpoint. Builders whose rolling success rate drops below
//      MIN_BUILDER_SUCCESS_RATE are deprioritised (moved to tail of list).
//      Metrics flushed to tracing every 100 total attempts.
// ─────────────────────────────────────────────────────────────────────────────

use alloy::primitives::{Bytes, TxHash};
use alloy::providers::Provider;
use eyre::Result;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{info, warn};

// ─────────────────────────────────────────────────────────────────────────────
// §4.3 — Builder performance record
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Default, Clone)]
pub struct BuilderStats {
    pub attempts:  u64,
    pub successes: u64,
    pub failures:  u64,
}

impl BuilderStats {
    /// Rolling success rate over all recorded attempts (0.0–1.0).
    /// Returns 1.0 for new builders (optimistic bootstrapping).
    pub fn success_rate(&self) -> f64 {
        if self.attempts == 0 { 1.0 }
        else { self.successes as f64 / self.attempts as f64 }
    }
}

/// Thread-safe builder metrics store. Arc-wrapped for cheap cloning across tasks.
#[derive(Clone, Default)]
pub struct BuilderTracker {
    pub inner: Arc<RwLock<HashMap<String, BuilderStats>>>,
}

impl BuilderTracker {
    pub fn new() -> Self {
        Self { inner: Arc::new(RwLock::new(HashMap::new())) }
    }

    pub fn record_attempt(&self, endpoint: &str) {
        self.inner.write().entry(endpoint.to_string()).or_default().attempts += 1;
    }

    pub fn record_success(&self, endpoint: &str) {
        self.inner.write().entry(endpoint.to_string()).or_default().successes += 1;
    }

    pub fn record_failure(&self, endpoint: &str) {
        self.inner.write().entry(endpoint.to_string()).or_default().failures += 1;
    }

    /// Return endpoints sorted by success rate (highest first).
    /// Endpoints below `min_rate` are pushed to the tail.
    pub fn ranked_builders(&self, all: &[String], min_rate: f64) -> Vec<String> {
        let map = self.inner.read();
        let mut with_rates: Vec<(String, f64)> = all.iter().map(|ep| {
            let rate = map.get(ep).map(|s| s.success_rate()).unwrap_or(1.0);
            (ep.clone(), rate)
        }).collect();

        with_rates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        let degraded = with_rates.iter().filter(|(_, r)| *r < min_rate).count();
        if degraded > 0 {
            warn!(degraded, "Builder(s) below min success rate — deprioritised (§4.3)");
        }

        with_rates.into_iter().map(|(ep, _)| ep).collect()
    }

    pub fn log_stats(&self) {
        for (ep, stats) in self.inner.read().iter() {
            info!(
                endpoint  = %ep,
                attempts  = stats.attempts,
                successes = stats.successes,
                failures  = stats.failures,
                rate_pct  = format!("{:.1}", stats.success_rate() * 100.0),
                "§4.3 Builder stats"
            );
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// §4.1 — Submission helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Berachain-native: submit a signed tx directly to the local node.
/// On Berachain there is no bundle relay — txs go direct.
pub async fn submit_transaction(
    provider:  &impl Provider,
    signed_tx: Bytes,
) -> Result<TxHash> {
    let pending = provider
        .send_raw_transaction(&signed_tx)
        .await
        .map_err(|e| eyre::eyre!("Transaction submission failed: {e}"))?;

    let hash = *pending.tx_hash();
    info!(tx_hash = ?hash, "Transaction submitted to local node");
    Ok(hash)
}

// NOTE (M2): `submit_to_eth_builders` (Flashbots-style `eth_sendBundle` fan-out)
// was removed. Berachain has no bundle relay — `eth_sendBundle` is unsupported,
// the function hard-errored on chain 80094, and it was never called. All
// submission goes through `submit_transaction` into the local CometBFT mempool.
// `BuilderTracker` is retained: it records local-node inclusion/revert rates.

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

/// Ethereum-side oracle front-running: submit bundles to N+1, N+2, N+3 in
/// parallel across all configured builder endpoints.
///
/// §4.1 — Three target blocks × N builders = one join_all call. Signing cost
///         is negligible. Bundles for N+2 and N+3 expire automatically when
///         their blockNumber passes if the N+1 bundle already landed.
///
/// §4.3 — Routes submissions through BuilderTracker so per-endpoint rates
///         accumulate and degrade bad builders over time.
pub async fn submit_to_eth_builders(
    signed_tx:     Bytes,
    current_block: u64,
    lookahead:     u8,
    tracker:       &BuilderTracker,
    chain_id:      u64,
) -> Result<()> {
    // Finding #15 / Grey Paper §11.1: eth_sendBundle is NOT supported on Berachain.
    // Guard here prevents accidental calls if this function is ever reached on mainnet.
    if chain_id == 80094 {
        error!(chain_id, "submit_to_eth_builders called on Berachain (chain 80094) — \
               eth_sendBundle is not supported. Submissions on Berachain must go through \
               the native CometBFT mempool. Aborting bundle submission.");
        return Err(eyre::eyre!(
            "eth_sendBundle not supported on Berachain (chain_id=80094)"
        ));
    }

    let all_builders: Vec<String> = [
        "FLASHBOTS_RELAY_URL",
        "TITAN_BUILDER_URL",
        "BEAVER_BUILD_URL",
        "RSYNC_BUILDER_URL",
        "BUILDER_0X69_URL",
    ]
    .iter()
    .filter_map(|k| std::env::var(k).ok())
    .filter(|u| !u.is_empty())
    .collect();

    // Finding #15: unwrap_or(0.30) on a production-critical rate is a banned pattern.
    // Require explicit parse; if unset, use documented default with a clear comment.
    let min_success_rate: f64 = match std::env::var("MIN_BUILDER_SUCCESS_RATE") {
        Ok(v)  => v.parse().map_err(|_| eyre::eyre!(
            "MIN_BUILDER_SUCCESS_RATE must be a valid f64, got: {v}"
        ))?,
        Err(_) => 0.30, // documented default: deprioritise builders below 30% success rate
    };
    let ranked = tracker.ranked_builders(&all_builders, min_success_rate);

    let client = reqwest::Client::new();
    let mut futs = Vec::new();

    for offset in 1..=(lookahead as u64) {
        let target = current_block + offset;
        for ep in &ranked {
            let client_  = client.clone();
            let url      = ep.clone();
            let tx       = signed_tx.clone();
            let tracker_ = tracker.clone();

            futs.push(tokio::spawn(async move {
                // Encode bytes as hex string for JSON payload
                let hex_tx = tx.iter().map(|b| format!("{:02x}", b)).collect::<String>();
                let body = serde_json::json!({
                    "jsonrpc": "2.0",
                    "method":  "eth_sendBundle",
                    "params": [{
                        "txs":         [format!("0x{hex_tx}")],
                        "blockNumber": format!("0x{:x}", target),
                    }],
                    "id": 1,
                });

                tracker_.record_attempt(&url);

                match client_.post(&url).json(&body).send().await {
                    Ok(resp) if resp.status().is_success() => {
                        // Actual inclusion tracked separately via wait_for_receipt
                    }
                    Ok(resp) => {
                        warn!(status = %resp.status(), builder = %url, block = target, "Builder error response");
                        tracker_.record_failure(&url);
                    }
                    Err(e) => {
                        warn!(error = %e, builder = %url, "Builder HTTP error");
                        tracker_.record_failure(&url);
                    }
                }
            }));
        }
    }

    futures::future::join_all(futs).await;

    // §4.3 — Periodic stats dump every 100 total attempts
    let total: u64 = tracker.inner.read().values().map(|s| s.attempts).sum();
    if total > 0 && total % 100 == 0 {
        tracker.log_stats();
    }

    Ok(())
}

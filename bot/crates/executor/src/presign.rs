// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Pre-Sign Engine
// broadcast is near-instant when the target spread is detected.
//
// At 55 bps the arb is borderline. We sign then, then broadcast the moment
// spread widens to the trigger threshold (65 bps for HoneyUsdc).
// ─────────────────────────────────────────────────────────────────────────────

use alloy::{
    network::{EthereumWallet, TransactionBuilder},
    primitives::{Address, Bytes, U256},
    providers::Provider,
    rpc::types::TransactionRequest,
    signers::local::PrivateKeySigner,
};
use dashmap::DashMap;
use eyre::Result;
use std::sync::{atomic::{AtomicU64, Ordering}, Arc};
use tracing::{debug, info};

use core_types::types::FlashSource;

#[derive(Debug, Clone)]
pub struct PreSignedTx {
    pub pair:         String,
    pub flash_source: FlashSource,
    pub signed_bytes: Bytes,
    pub signed_at_ms: u128,
    /// The spread at which this was pre-signed
    pub spread_bps:   u64,
    /// nonce used — must be re-signed if stale
    pub nonce:        u64,
}

pub struct PreSignEngine {
    signer:    PrivateKeySigner,
    wallet:    EthereumWallet,
    cache:     Arc<DashMap<String, PreSignedTx>>,
    chain_id:  u64,
    arb_addr:  Address,
}

impl PreSignEngine {
    pub fn new(signer: PrivateKeySigner, chain_id: u64, arb_addr: Address) -> Self {
        let wallet = EthereumWallet::from(signer.clone());
        Self {
            signer,
            wallet,
            cache:    Arc::new(DashMap::new()),
            chain_id,
            arb_addr,
        }
    }

    /// Pre-sign at 55 bps (break-even). Stores result; caller decides when to broadcast.
    pub async fn presign_at_breakeven<P: Provider + Clone>(
        &self,
        provider:     &P,
        nonce_counter: &Arc<AtomicU64>,
        pair_name:    &str,
        calldata:     Bytes,
        flash_source: FlashSource,
        spread_bps:   u64,
        priority_fee: U256,
        max_fee:      U256,
    ) -> Result<()> {
        // Only pre-sign at or above break-even, below trigger
        if spread_bps < flash_source.break_even_bps()
            || spread_bps >= flash_source.trigger_threshold_bps()
        {
            return Ok(());
        }

        // Use shared AtomicU64 counter — consistent nonce source across the codebase.
        // Avoids a theoretical race where a concurrent live tx and a presign
        // both call get_transaction_count and see the same pending nonce.
        let nonce = nonce_counter.load(Ordering::SeqCst);

        let tx = TransactionRequest::default()
            .with_to(self.arb_addr)
            .with_input(calldata)
            .with_nonce(nonce)
            .with_chain_id(self.chain_id)
            .with_max_priority_fee_per_gas(priority_fee.to::<u128>())
            .with_max_fee_per_gas(max_fee.to::<u128>())
            .with_gas_limit(500_000u64); // matches live tx — must be identical

        let signed = self.wallet
            .sign_transaction_builder(tx)
            .await?
            .encoded_2718()
            .into();

        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();

        debug!(pair = pair_name, spread_bps, "Pre-signed at break-even");

        self.cache.insert(pair_name.to_string(), PreSignedTx {
            pair:         pair_name.to_string(),
            flash_source,
            signed_bytes: signed,
            signed_at_ms: now_ms,
            spread_bps,
            nonce,
        });

        Ok(())
    }

    /// Retrieve a pre-signed tx if still valid (nonce unchanged, <500ms old).
    pub fn get_presigned(&self, pair_name: &str, current_nonce: u64) -> Option<PreSignedTx> {
        let entry = self.cache.get(pair_name)?;
        let tx    = entry.value().clone();

        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();

        // Stale if >500ms old or nonce has advanced
        if tx.nonce != current_nonce || now_ms - tx.signed_at_ms > 500 {
            let reason = if tx.nonce != current_nonce { "nonce_advanced" } else { "expired" };
            debug!(pair = pair_name, reason, age_ms = now_ms - tx.signed_at_ms, "Pre-signed tx invalidated");
            drop(entry);
            self.cache.remove(pair_name);
            return None;
        }

        Some(tx)
    }

    /// Broadcast a pre-signed raw transaction.
    pub async fn broadcast<P: Provider + Clone>(
        &self,
        provider: &P,
        raw:      Bytes,
        pair:     &str,
    ) -> Result<alloy::primitives::TxHash> {
        info!(pair, "Broadcasting pre-signed tx");
        let hash = provider
            .send_raw_transaction(&raw)
            .await?
            .tx_hash()
            .clone();
        Ok(hash)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Accessors required by sign_tx() in main.rs
// §1.1 — wallet() and signer_address() expose only what's needed for signing;
//        the raw private key material is never surfaced outside this module.
// ─────────────────────────────────────────────────────────────────────────────
impl PreSignEngine {
    /// Returns a clone of the EthereumWallet for use in sign_tx().
    /// The underlying PrivateKeySigner is wrapped — no raw bytes exposed.
    pub fn wallet(&self) -> EthereumWallet {
        self.wallet.clone()
    }

    /// Returns the signer's Ethereum address (public, not sensitive).
    pub fn signer_address(&self) -> Address {
        self.signer.address()
    }

    /// Returns the chain ID this engine was constructed for.
    pub fn chain_id(&self) -> u64 {
        self.chain_id
    }
}

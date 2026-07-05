// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Daily Gas Budget Guard
// Alert at 90% consumed. Block new trades at 100%.
// ─────────────────────────────────────────────────────────────────────────────

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tracing::warn;

use crate::watchdog::send_alert;

pub struct GasBudget {
    /// Total gas consumed today in gwei
    consumed_gwei:  Arc<AtomicU64>,
    /// Hard ceiling per day in gwei
    daily_limit:    u64,
    /// Whether we have already fired the 90% alert
    alerted_90pct:  Arc<std::sync::atomic::AtomicBool>,
    /// Telegram credentials — validated at startup, passed in explicitly (C6).
    tg_token:       String,
    tg_chat_id:     String,
}

impl GasBudget {
    pub fn new(daily_limit_gwei: u64, tg_token: String, tg_chat_id: String) -> Self {
        Self {
            consumed_gwei: Arc::new(AtomicU64::new(0)),
            daily_limit:   daily_limit_gwei,
            alerted_90pct: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            tg_token,
            tg_chat_id,
        }
    }

    /// Record gas spent by a single transaction.
    /// Returns false if the budget is now exhausted (caller should pause).
    pub async fn record_spend(&self, gas_gwei: u64) -> bool {
        let prev = self.consumed_gwei.fetch_add(gas_gwei, Ordering::Relaxed);
        let new  = prev + gas_gwei;

        let pct = new as f64 / self.daily_limit as f64 * 100.0;

        // Alert at 90%, once per day
        if pct >= 90.0 && !self.alerted_90pct.swap(true, Ordering::Relaxed) {
            let p = pct;
            warn!(pct, "Gas budget 90% consumed — alert only");
            send_alert(&self.tg_token, &self.tg_chat_id, &format!(
                "⚠️ SHRIKE GAS BUDGET {p:.1}% consumed today. Approaching daily limit — monitor closely."
            )).await;
        }

        new < self.daily_limit
    }

    pub fn is_exhausted(&self) -> bool {
        self.consumed_gwei.load(Ordering::Relaxed) >= self.daily_limit
    }

    /// Reset at start of each UTC day
    pub fn reset_daily(&self) {
        self.consumed_gwei.store(0, Ordering::Relaxed);
        self.alerted_90pct.store(false, Ordering::Relaxed);
    }

    pub fn consumed_gwei(&self) -> u64 {
        self.consumed_gwei.load(Ordering::Relaxed)
    }

    pub fn remaining_gwei(&self) -> u64 {
        self.daily_limit.saturating_sub(self.consumed_gwei.load(Ordering::Relaxed))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — BGT Balance Monitor + Escalating Alerts
//
// §5.3 improvements over v1:
//     (BGT_HIGH_THRESHOLD_WEI, default 5× the standard threshold).
//     dead man's switch can detect > 24 h of no acknowledgement.
//     a manual acknowledgement, escalate to a second alert channel
//     (PAGERDUTY_WEBHOOK or SECONDARY_ALERT_URL env var).
//     escalation clock.
// ─────────────────────────────────────────────────────────────────────────────

use alloy::{
    primitives::{Address, U256},
    providers::Provider,
    sol,
};
use eyre::Result;
use std::sync::{Arc, Mutex};
use tracing::{info, warn};

use crate::watchdog::send_alert;

sol! {
    #[allow(missing_docs)]
    interface IERC20 {
        function balanceOf(address owner) external view returns (uint256);
    }
}

sol! {
    #[allow(missing_docs)]
    interface IInfraredVault {
        function stake(uint256 amount) external;
    }
}

/// Escalation state shared between the alert function and the API endpoint
/// that operators use to acknowledge an alert.
#[derive(Clone, Default)]
pub struct BgtAlertState {
    /// Unix timestamp (seconds) of the last alert fire. None = never fired.
    pub last_alert_ts: Arc<Mutex<Option<u64>>>,
    /// True once the high-threshold alert has been sent and is awaiting ACK.
    pub awaiting_ack:  Arc<Mutex<bool>>,
}

impl BgtAlertState {
    pub fn new() -> Self {
        Self {
            last_alert_ts: Arc::new(Mutex::new(None)),
            awaiting_ack:  Arc::new(Mutex::new(false)),
        }
    }

    /// Reset the escalation clock. Call from PATCH /api/params or a
    /// dedicated POST /api/bgt-ack endpoint.
    pub fn acknowledge(&self) {
        *self.last_alert_ts.lock().unwrap() = Some(now_secs());
        *self.awaiting_ack.lock().unwrap()  = false;
        info!("BGT high-accumulation alert acknowledged");
    }
}

/// Returns the BGT balance of `wallet` by calling balanceOf on `bgt_token`.
pub async fn get_bgt_balance<P: Provider + Clone>(
    provider:  &P,
    bgt_token: Address,
    wallet:    Address,
) -> Result<U256> {
    let contract = IERC20::new(bgt_token, provider.clone());
    let bal = contract.balanceOf(wallet).call().await?;
    Ok(bal._0)
}

/// §5.3 — Full two-threshold BGT alert with dead man's switch.
///
/// Call once per session (startup) or periodically from a monitoring task.
/// `standard_threshold` and `high_threshold` come from `BotParams`.
pub async fn check_bgt_thresholds<P: Provider + Clone>(
    provider:           &P,
    bgt_token:          Address,
    wallet:             Address,
    standard_threshold: U256,
    high_threshold:     U256,
    state:              &BgtAlertState,
) -> Result<()> {
    let balance = get_bgt_balance(provider, bgt_token, wallet).await?;
    let bal_fmt = format_honey(balance);

    if balance < standard_threshold {
        info!(balance = %bal_fmt, "BGT balance below standard threshold — no action");
        return Ok(());
    }

    let now = now_secs();

    // ── Standard threshold exceeded ───────────────────────────────────────────
    if balance >= standard_threshold && balance < high_threshold {
        warn!(balance = %bal_fmt, "BGT balance exceeds standard threshold");
        send_alert(&format!(
            "💰 SHRIKE BGT ALERT: Wallet holds {bal_fmt} BGT — exceeds standard threshold. Consider converting to iBGT."
        )).await;
        *state.last_alert_ts.lock().unwrap() = Some(now);
        return Ok(());
    }

    // ── High-accumulation threshold exceeded ──────────────────────────────────
    warn!(balance = %bal_fmt, "BGT balance exceeds HIGH accumulation threshold");
    send_alert(&format!(
        "🚨 SHRIKE BGT HIGH ALERT: Wallet holds {bal_fmt} BGT — exceeds HIGH threshold ({} BGT). Immediate attention required.",
        format_honey(high_threshold)
    )).await;

    *state.awaiting_ack.lock().unwrap() = true;
    *state.last_alert_ts.lock().unwrap() = Some(now);

    // ── Dead man's switch: escalate if not acknowledged within 24 h ───────────
    if *state.awaiting_ack.lock().unwrap() {
        let last = state.last_alert_ts.lock().unwrap().unwrap_or(0);
        let hours_since = (now.saturating_sub(last)) / 3600;

        if hours_since >= 24 {
            warn!("BGT dead man's switch triggered — escalating to secondary channel");
            escalate_to_secondary(&format!(
                "SHRIKE BGT ESCALATION: {bal_fmt} BGT unacknowledged for {hours_since}h. Manual intervention required NOW."
            )).await;
        }
    }

    Ok(())
}

/// Legacy helper retained for startup calls in main.rs.
/// Delegates to the two-threshold version with zero state (no escalation).
pub async fn alert_if_bgt_threshold_exceeded<P: Provider + Clone>(
    provider:      &P,
    bgt_token:     Address,
    wallet:        Address,
    threshold_wei: U256,
) -> Result<()> {
    let state    = BgtAlertState::new();
    let high     = threshold_wei * U256::from(5u64);
    check_bgt_thresholds(provider, bgt_token, wallet, threshold_wei, high, &state).await
}

/// Send to PAGERDUTY_WEBHOOK or SECONDARY_ALERT_URL if configured.
async fn escalate_to_secondary(message: &str) {
    let url = std::env::var("PAGERDUTY_WEBHOOK")
        .or_else(|_| std::env::var("SECONDARY_ALERT_URL"))
        .unwrap_or_default();

    if url.is_empty() {
        warn!("No secondary alert channel configured — escalation not sent: {message}");
        return;
    }

    let client = reqwest::Client::new();
    let _ = client
        .post(&url)
        .json(&serde_json::json!({
            "routing_key": std::env::var("PAGERDUTY_ROUTING_KEY").unwrap_or_default(),
            "event_action": "trigger",
            "payload": {
                "summary":  message,
                "severity": "critical",
                "source":   "shrike-bot",
            }
        }))
        .send()
        .await;
}

fn format_honey(wei: U256) -> String {
    let decimals = U256::from(10u64.pow(18));
    let whole    = wei / decimals;
    let frac     = (wei % decimals).to::<u64>() / 10u64.pow(14);
    format!("{whole}.{frac:04}")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

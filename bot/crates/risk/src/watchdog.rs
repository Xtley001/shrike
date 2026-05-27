// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Chain Halt Watchdog + Telegram Alert Bot
//
// Alert triggers (priority only, no news/correlation checking):
//
// Telegram bot commands: /status /pause /unpause /balance
// Auto-resume: bot auto-unpauses when chain resumes after a halt.
// ─────────────────────────────────────────────────────────────────────────────

use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};
use tokio::time::{sleep, Duration};
use tracing::{error, info, warn};

use crate::revert_tracker::RevertTracker;

pub struct ChainWatchdog {
    pub last_block_time_ms:   Arc<AtomicU64>,
    pub last_block_number:    Arc<AtomicU64>,
    pub halt_threshold_ms:    u64,  // 10s = 5 missed 2s blocks
    pub block_lag_threshold:  u64,  // 10 missed blocks = auto-pause
    pub bot_paused:           Arc<AtomicBool>,
    pub revert_tracker:       Arc<RevertTracker>,
    /// True when paused specifically due to chain halt — cleared on resume
    chain_halt_paused:        Arc<AtomicBool>,
    /// Telegram credentials — required at startup, never silently empty
    pub tg_token:             String,
    pub tg_chat_id:           String,
}

impl ChainWatchdog {
    pub fn new(
        bot_paused:     Arc<AtomicBool>,
        revert_tracker: Arc<RevertTracker>,
        tg_token:       String,
        tg_chat_id:     String,
    ) -> Self {
        let now = now_ms();
        Self {
            last_block_time_ms:  Arc::new(AtomicU64::new(now)),
            last_block_number:   Arc::new(AtomicU64::new(0)),
            halt_threshold_ms:   10_000,
            block_lag_threshold: 10,
            bot_paused,
            revert_tracker,
            chain_halt_paused:   Arc::new(AtomicBool::new(false)),
            tg_token,
            tg_chat_id,
        }
    }

    pub fn record_block(&self, block_number: u64) {
        self.last_block_time_ms.store(now_ms(), Ordering::Relaxed);
        self.last_block_number.store(block_number, Ordering::Relaxed);

        // Auto-resume after chain halt — only clear halt-triggered pauses
        if self.chain_halt_paused.load(Ordering::Relaxed) {
            info!(block_number, "Chain resumed — auto-unpausing bot");
            self.chain_halt_paused.store(false, Ordering::Relaxed);
            self.bot_paused.store(false, Ordering::Relaxed);
            let bn = block_number;
            let (tok, cid) = (self.tg_token.clone(), self.tg_chat_id.clone());
            tokio::spawn(async move {
                send_alert(&tok, &cid, &format!(
                    "✅ SHRIKE CHAIN RESUMED at block {bn}. Bot auto-unpaused."
                )).await;
            });
        }
    }

    /// Background task — runs every second.
    pub async fn run(self: Arc<Self>) {
        // Spawn Telegram command listener in parallel
        {
            let wdog = Arc::clone(&self);
            tokio::spawn(async move { wdog.run_telegram_listener().await });
        }

        let mut last_revert_check_ms = now_ms();

        loop {
            sleep(Duration::from_secs(1)).await;

            let now     = now_ms();
            let last    = self.last_block_time_ms.load(Ordering::Relaxed);
            let elapsed = now.saturating_sub(last);

            // ── Chain halt detection ──────────────────────────────────────────
            if elapsed > self.halt_threshold_ms {
                if !self.bot_paused.load(Ordering::Relaxed) {
                    error!(elapsed_ms = elapsed, "CHAIN HALT — auto-pausing bot");
                    self.bot_paused.store(true, Ordering::Relaxed);
                    self.chain_halt_paused.store(true, Ordering::Relaxed);
                    let ms = elapsed;
                    let (tok, cid) = (self.tg_token.clone(), self.tg_chat_id.clone());
                    tokio::spawn(async move {
                        send_alert(&tok, &cid, &format!(
                            "🚨 SHRIKE CHAIN HALT: No block for {ms}ms. Bot auto-paused. Will auto-resume on next block."
                        )).await;
                    });
                }
            }

            // ── Revert rate check every 60 seconds ────────────────────────────
            if now.saturating_sub(last_revert_check_ms) > 60_000 {
                last_revert_check_ms = now;
                let rate = self.revert_tracker.global_recent_revert_rate(100);
                if rate > 0.20 && !self.bot_paused.load(Ordering::Relaxed) {
                    warn!(rate_pct = rate * 100.0, "HIGH REVERT RATE — auto-pausing");
                    self.bot_paused.store(true, Ordering::Relaxed);
                    let (tok, cid) = (self.tg_token.clone(), self.tg_chat_id.clone());
                    tokio::spawn(async move {
                        send_alert(&tok, &cid, &format!(
                            "🚨 SHRIKE HIGH REVERT RATE: {:.1}% in last window. Bot auto-paused. Use /unpause after investigating.",
                            rate * 100.0
                        )).await;
                    });
                }
            }

            // ── Disk usage check every 5 minutes ─────────────────────────────
            if now % 300_000 < 1_000 {
                if let Some(pct) = disk_usage_pct() {
                    if pct > 85.0 {
                        let p = pct;
                        let (tok, cid) = (self.tg_token.clone(), self.tg_chat_id.clone());
                        tokio::spawn(async move {
                            send_alert(&tok, &cid, &format!(
                                "⚠️ SHRIKE DISK {p:.1}% FULL. Chain data growing — free space soon."
                            )).await;
                        });
                    }
                }
            }
        }
    }

    /// Telegram polling loop — listens for bot commands.
    /// Commands: /status /pause /unpause /balance
    async fn run_telegram_listener(self: Arc<Self>) {
        let token   = self.tg_token.clone();
        let chat_id = self.tg_chat_id.clone();

        if token.is_empty() || chat_id.is_empty() {
            warn!("Telegram credentials not set — command listener inactive");
            return;
        }

        let client = reqwest::Client::new();
        let mut last_update_id: i64 = 0;

        info!("Telegram command listener active");

        loop {
            sleep(Duration::from_secs(2)).await;

            let url = format!(
                "https://api.telegram.org/bot{token}/getUpdates?offset={}&timeout=10",
                last_update_id + 1
            );

            let resp = match client.get(&url).send().await {
                Ok(r) => r,
                Err(_) => { sleep(Duration::from_secs(5)).await; continue; }
            };

            let json: serde_json::Value = match resp.json().await {
                Ok(j) => j,
                Err(_) => continue,
            };

            let updates = match json["result"].as_array() {
                Some(a) => a.clone(),
                None    => continue,
            };

            for update in &updates {
                let update_id = update["update_id"].as_i64().unwrap_or(0);
                if update_id > last_update_id {
                    last_update_id = update_id;
                }

                let from_chat = update["message"]["chat"]["id"]
                    .as_i64()
                    .unwrap_or(0)
                    .to_string();

                if from_chat != chat_id { continue; } // ignore other chats

                let text = update["message"]["text"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_lowercase();

                let reply = match text.as_str() {
                    "/status" => {
                        let paused  = self.bot_paused.load(Ordering::Relaxed);
                        let last_b  = self.last_block_number.load(Ordering::Relaxed);
                        let elapsed = now_ms().saturating_sub(self.last_block_time_ms.load(Ordering::Relaxed));
                        let rrate   = self.revert_tracker.global_recent_revert_rate(100);
                        format!(
                            "📊 SHRIKE STATUS\nState: {}\nLast block: #{last_b} ({elapsed}ms ago)\nRevert rate: {:.1}%",
                            if paused { "⏸ PAUSED" } else { "▶️ RUNNING" },
                            rrate * 100.0
                        )
                    }
                    "/pause" => {
                        self.bot_paused.store(true, Ordering::Relaxed);
                        info!("Bot paused via Telegram command");
                        "⏸ Bot PAUSED via Telegram command.".to_string()
                    }
                    "/unpause" => {
                        // Only allow if chain is live
                        let elapsed = now_ms().saturating_sub(self.last_block_time_ms.load(Ordering::Relaxed));
                        if elapsed > self.halt_threshold_ms {
                            format!("❌ Chain appears halted ({elapsed}ms since last block). Cannot unpause.")
                        } else {
                            self.bot_paused.store(false, Ordering::Relaxed);
                            self.chain_halt_paused.store(false, Ordering::Relaxed);
                            info!("Bot unpaused via Telegram command");
                            "▶️ Bot UNPAUSED via Telegram command.".to_string()
                        }
                    }
                    "/balance" => {
                        // Basic executor balance placeholder — populated at runtime
                        "💰 Use /status for full stats. Balance check: check profit wallet on-chain.".to_string()
                    }
                    _ => continue, // ignore unknown commands
                };

                // Send reply
                let send_url = format!("https://api.telegram.org/bot{token}/sendMessage");
                client
                    .post(&send_url)
                    .json(&serde_json::json!({
                        "chat_id": chat_id,
                        "text":    reply
                    }))
                    .send()
                    .await
                    .ok();
            }
        }
    }
}

// ── Standalone alert helper ───────────────────────────────────────────────────

/// Send a Telegram alert. `tg_token` and `tg_chat_id` must be pre-validated at
/// startup (see `main()`) and passed explicitly — never re-read from env here.
pub async fn send_alert(tg_token: &str, tg_chat_id: &str, message: &str) {
    let token   = tg_token;
    let chat_id = tg_chat_id;

    if token.is_empty() || chat_id.is_empty() {
        // Should never reach here if startup validation passed; log loudly.
        error!("send_alert called with empty Telegram credentials — alert NOT sent: {message}");
        return;
    }

    let url    = format!("https://api.telegram.org/bot{token}/sendMessage");
    let client = reqwest::Client::new();
    if let Err(e) = client
        .post(&url)
        .json(&serde_json::json!({ "chat_id": chat_id, "text": message }))
        .send()
        .await
    {
        error!("Failed to send Telegram alert: {e}");
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn disk_usage_pct() -> Option<f64> {
    // Read /proc/statvfs for root filesystem
    #[cfg(target_os = "linux")]
    {
        use std::ffi::CString;
        let path = CString::new("/").ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        let ret = unsafe { libc::statvfs(path.as_ptr(), &mut stat) };
        if ret != 0 { return None; }
        let total = stat.f_blocks as f64 * stat.f_frsize as f64;
        let free  = stat.f_bfree  as f64 * stat.f_frsize as f64;
        if total == 0.0 { return None; }
        Some((1.0 - free / total) * 100.0)
    }
    #[cfg(not(target_os = "linux"))]
    { None }
}

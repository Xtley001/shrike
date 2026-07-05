use alloy::primitives::Address;
use std::env;

// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Address Configuration
// All addresses loaded from environment. Never hardcoded.
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct Addresses {
    // ── Flash capital pools (Kodiak V3, Grey Paper §4) ────────────────────────
    pub honey_usdc_pool:  Address,
    pub honey_weth_pool:  Address,
    pub wbtc_honey_pool:  Address,

    // ── All 10 arb pool addresses (Grey Paper §7) ─────────────────────────────
    pub bera_honey_pool:  Address,
    pub bera_usdc_pool:   Address,
    pub ibgt_honey_pool:  Address,
    pub stbera_bera_pool: Address,
    pub wbtc_usdc_pool:   Address,
    pub weth_usdc_pool:   Address,
    pub weth_bera_pool:   Address,

    // ── BEX pool addresses ────────────────────────────────────────────────────
    pub bex_bera_honey:   Address,  // BEX BERA/HONEY pool

    // ── DEX routers / protocol contracts ─────────────────────────────────────
    pub kodiak_v3_quoter: Address,
    pub woofi_woo_pp:     Address,
    pub brownfi_pool:     Address,
    pub multicall3:       Address,

    // ── Deployed contract ─────────────────────────────────────────────────────
    pub arb_contract:     Address,
    pub profit_wallet:    Address,

    // ── Token addresses ───────────────────────────────────────────────────────
    pub honey_token:      Address,
    pub usdc_token:       Address,
    pub weth_token:       Address,
    pub wbtc_token:       Address,
    pub bera_token:       Address,
    pub ibgt_token:       Address,
    pub stbera_token:     Address,

    // ── BGT / Infrared ────────────────────────────────────────────────────────
    pub infrared_vault:   Address,
}

impl Addresses {
    pub fn from_env() -> eyre::Result<Self> {
        Ok(Self {
            honey_usdc_pool:    env_addr("HONEY_USDC_POOL")?,
            honey_weth_pool:    env_addr("HONEY_WETH_POOL")?,
            wbtc_honey_pool:    env_addr("WBTC_HONEY_POOL")?,
            bera_honey_pool:    env_addr("BERA_HONEY_POOL")?,
            bera_usdc_pool:     env_addr("BERA_USDC_POOL")?,
            ibgt_honey_pool:    env_addr("IBGT_HONEY_POOL")?,
            stbera_bera_pool:   env_addr_or("STBERA_BERA_POOL", "0x0000000000000000000000000000000000000000")?,
            wbtc_usdc_pool:     env_addr("WBTC_USDC_POOL")?,
            weth_usdc_pool:     env_addr("WETH_USDC_POOL")?,
            weth_bera_pool:     env_addr("WETH_BERA_POOL")?,
            bex_bera_honey:     env_addr("BEX_BERA_HONEY_POOL")?,   // active pair — must be set
            kodiak_v3_quoter:   env_addr("KODIAK_V3_QUOTER")?,
            woofi_woo_pp:       env_addr("WOOFI_WOO_PP")?,
            brownfi_pool:       env_addr("BROWNFI_POOL")?,           // active pair — must be set
            multicall3:         env_addr_or("MULTICALL3",      "0xcA11bde05977b3631167028862bE2a173976CA11")?,
            arb_contract:       env_addr("ARB_CONTRACT_ADDRESS")?,
            profit_wallet:      env_addr("PROFIT_WALLET_ADDRESS")?,
            honey_token:        env_addr("HONEY_TOKEN")?,
            usdc_token:         env_addr("USDC_TOKEN")?,
            weth_token:         env_addr("WETH_TOKEN")?,
            wbtc_token:         env_addr("WBTC_TOKEN")?,
            bera_token:         env_addr("BERA_TOKEN")?,
            ibgt_token:         env_addr("IBGT_TOKEN")?,
            stbera_token:       env_addr_or("STBERA_TOKEN", "0x0000000000000000000000000000000000000000")?,
            infrared_vault:     env_addr_or("INFRARED_VAULT", "0x0000000000000000000000000000000000000000")?,
        })
    }
}

/// §1.2 — Manual Debug: suppress address dump from panic/tracing output.
impl std::fmt::Debug for Addresses {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Addresses")
            .field("arb_contract",  &self.arb_contract)
            .field("profit_wallet", &self.profit_wallet)
            .field("...", &"<pool addresses elided>")
            .finish()
    }
}

fn env_addr(key: &str) -> eyre::Result<Address> {
    let val = env::var(key)
        .map_err(|_| eyre::eyre!("Missing env var: {key}"))?;
    val.parse::<Address>()
        .map_err(|_| eyre::eyre!("Invalid address in {key}: {val}"))
}

fn env_addr_or(key: &str, default: &str) -> eyre::Result<Address> {
    let val = env::var(key).unwrap_or_else(|_| default.to_string());
    val.parse::<Address>()
        .map_err(|_| eyre::eyre!("Invalid address in {key}: {val}"))
}

// ─────────────────────────────────────────────────────────────────────────────
// Bot Parameters — aggressive from day one (Phase 4 hardware always)
// §5.2 — Wrap in Arc<parking_lot::RwLock> for hot-patch via PATCH /api/params.
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct BotParams {
    pub min_profit_honey_wei:  alloy::primitives::U256,
    pub daily_gas_budget_gwei: u64,
    pub max_priority_fee_gwei: u64,
    /// Circuit breaker: auto-pause if daily realized losses exceed this
    pub max_daily_loss_honey:  alloy::primitives::U256,
    /// Max concurrent live arb transactions (semaphore)
    pub max_concurrent_trades: usize,
    /// §4.1 — Submit bundles targeting N+1 through N+lookahead (1–3)
    pub bundle_block_lookahead: u8,
    /// §4.2 — Attach EIP-2930 access lists to every submitted tx
    pub use_access_lists: bool,
    /// §3.1 — Cap flash size at this % of live pool reserve (0–100)
    pub flash_reserve_pct: u8,
    /// §5.3 — BGT balance alert threshold (wei)
    pub bgt_alert_threshold_wei: alloy::primitives::U256,
    /// §5.3 — BGT high-accumulation alert threshold (wei)
    pub bgt_high_threshold_wei: alloy::primitives::U256,
}

/// §1.2 — Never expose key material via Debug. BotParams has no secrets
/// but keeping it clean prevents accidental adjacent leaks.
impl std::fmt::Debug for BotParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BotParams")
            .field("min_profit_honey_wei",  &self.min_profit_honey_wei)
            .field("daily_gas_budget_gwei", &self.daily_gas_budget_gwei)
            .field("max_priority_fee_gwei", &self.max_priority_fee_gwei)
            .field("max_concurrent_trades", &self.max_concurrent_trades)
            .field("bundle_block_lookahead",&self.bundle_block_lookahead)
            .field("use_access_lists",      &self.use_access_lists)
            .field("flash_reserve_pct",     &self.flash_reserve_pct)
            .finish()
    }
}

impl BotParams {
    pub fn from_env() -> eyre::Result<Self> {
        use alloy::primitives::U256;
        Ok(Self {
            min_profit_honey_wei: U256::from(
                env::var("MIN_PROFIT_HONEY_WEI")?.parse::<u128>()?
            ),
            daily_gas_budget_gwei:  env::var("DAILY_GAS_BUDGET_GWEI")?.parse()?,
            max_priority_fee_gwei:  env::var("MAX_PRIORITY_FEE_GWEI")?.parse()?,
            max_daily_loss_honey: U256::from(
                env::var("MAX_DAILY_LOSS_HONEY_WEI")
                    .map_err(|_| eyre::eyre!("MAX_DAILY_LOSS_HONEY_WEI not set"))?
                    .parse::<u128>()?
            ),
            // Operational params — safe documented defaults; optionally override in .env
            // Default 1 (was 2): >1 in-flight arb shares one hot nonce path.
            // Keep at 1 until nonce discipline is proven under load (README, H6).
            max_concurrent_trades: env::var("MAX_CONCURRENT_TRADES")
                .ok().and_then(|v| v.parse().ok()).unwrap_or(1),
            // §4.1 — default 3 blocks: N+1, N+2, N+3
            bundle_block_lookahead: env::var("BUNDLE_BLOCK_LOOKAHEAD")
                .ok().and_then(|v| v.parse().ok()).unwrap_or(3),
            // §4.2 — access lists on by default
            use_access_lists: env::var("USE_ACCESS_LISTS")
                .ok().map(|v| v == "true" || v == "1").unwrap_or(true),
            // §3.1 — required: capital-proportional; no safe universal default
            flash_reserve_pct: env::var("FLASH_RESERVE_PCT")
                .map_err(|_| eyre::eyre!("FLASH_RESERVE_PCT not set"))?
                .parse()?,
            // §5.3 — required: operator must set per their BGT holdings
            bgt_alert_threshold_wei: U256::from(
                env::var("BGT_ALERT_THRESHOLD_WEI")
                    .map_err(|_| eyre::eyre!("BGT_ALERT_THRESHOLD_WEI not set"))?
                    .parse::<u128>()?
            ),
            // §5.3 — required: operator must set per their BGT holdings
            bgt_high_threshold_wei: U256::from(
                env::var("BGT_HIGH_THRESHOLD_WEI")
                    .map_err(|_| eyre::eyre!("BGT_HIGH_THRESHOLD_WEI not set"))?
                    .parse::<u128>()?
            ),
        })
    }
}

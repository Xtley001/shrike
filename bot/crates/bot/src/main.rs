// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Main Block Loop  v2.3
// ─────────────────────────────────────────────────────────────────────────────

use alloy::{
    primitives::{Address, Bytes, U256},
    providers::Provider,
    rpc::types::BlockNumberOrTag,
    signers::local::PrivateKeySigner,
    sol,
};
use dashmap::DashMap;
use eyre::Result;
use futures_util::StreamExt;
use parking_lot::RwLock;
use secrecy::{ExposeSecret, SecretString};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

use core_types::{
    constants::{Addresses, BotParams},
    types::{ArbPair, Dex, FlashSource, Pool, PoolState, ThreeHopRoute},
};
use executor::{
    access_list::{build_access_lists, AccessListCache},
    builder,
    presign::PreSignEngine,
    submit::{submit_transaction, BuilderTracker},
};
use feeds::spread::{compute_best_spread, spread_from_sqrt_prices, SpreadResult};
use risk::{
    bgt::{BgtAlertState, check_bgt_thresholds},
    gas_budget::GasBudget,
    watchdog::{send_alert, ChainWatchdog},
    RevertTracker,
};
use sim::{
    evm::RevmSimulator,
    quoter::{quote_exact_input_single, quote_exact_input_v2, quote_three_hop},
};
use sizing::optimizer::Optimizer;
use api::routes::{ApiState, build_router};
use depth::flash_source_depth;

// ── Gas limit constants ───────────────────────────────────────────────────────
const ARB_GAS_LIMIT_2HOP: u64 = 500_000;
const ARB_GAS_LIMIT_3HOP: u64 = 700_000;
const ARB_GAS_LIMIT_SIM:  u64 = 800_000;

// ── DashMap key type — (pool_address, token0, token1) ───────────────────────
// Using a 3-tuple avoids key collisions when multiple pairs share the same
// pool address but different token configurations (e.g. WooFi WooPP).
type PoolKey = (Address, Address, Address);

fn pool_key(pool: &Pool) -> PoolKey {
    (pool.address, pool.token0, pool.token1)
}

// ─────────────────────────────────────────────────────────────────────────────
// Pair + route configuration — launch set (5 structurally valid pairs)
// ─────────────────────────────────────────────────────────────────────────────

fn build_arb_pairs(a: &Addresses) -> Vec<ArbPair> {
    // ── LAUNCH SET — 5 pairs with correct token paths ─────────────────────────
    // Removed pairs (wrong flash token / token path — need restructuring):
    //   BERA/USDC:   flash=HONEY, buyPool=BERA/USDC  — HONEY not in buy pool
    //   WETH/BERA:   flash=HONEY, buyPool=WETH/BERA   — HONEY not in buy pool
    //   stBERA/BERA: strategy impossible as 2-pool (shared-token problem)
    //   WBTC/USDC:   flash=WBTC,  sellPool=WBTC/HONEY — no USDC in sell pool
    //   WETH/USDC:   flash=HONEY, buyPool=WETH/USDC   — HONEY not in buy pool
    vec![
        // ── Tier 1 — WooFi oracle lag (highest expected frequency) ─────────
        ArbPair {
            name: "HONEY/USDC".into(), tier: 1,
            buy_pool:  Pool { address: a.honey_usdc_pool, dex: Dex::KodiakV3, fee_bps: 5,  token0: a.honey_token, token1: a.usdc_token },
            sell_pool: Pool { address: a.woofi_woo_pp,    dex: Dex::WooFi,    fee_bps: 10, token0: a.honey_token, token1: a.usdc_token },
            flash_source: FlashSource::HoneyUsdc, min_spread_bps: 65, max_size_usd: Some(500_000),
        },
        ArbPair {
            name: "HONEY/WETH".into(), tier: 1,
            buy_pool:  Pool { address: a.honey_weth_pool, dex: Dex::KodiakV3, fee_bps: 30, token0: a.honey_token, token1: a.weth_token },
            sell_pool: Pool { address: a.woofi_woo_pp,    dex: Dex::WooFi,    fee_bps: 10, token0: a.honey_token, token1: a.weth_token },
            flash_source: FlashSource::HoneyWeth, min_spread_bps: 90, max_size_usd: Some(300_000),
        },
        ArbPair {
            name: "WBTC/HONEY".into(), tier: 1,
            buy_pool:  Pool { address: a.wbtc_honey_pool, dex: Dex::KodiakV3, fee_bps: 30, token0: a.wbtc_token, token1: a.honey_token },
            sell_pool: Pool { address: a.woofi_woo_pp,    dex: Dex::WooFi,    fee_bps: 10, token0: a.wbtc_token, token1: a.honey_token },
            flash_source: FlashSource::WbtcHoney, min_spread_bps: 100, max_size_usd: Some(200_000),
        },
        // ── Tier 2 — BEX cross-pool ────────────────────────────────────────
        ArbPair {
            name: "BERA/HONEY".into(), tier: 2,
            buy_pool:  Pool { address: a.bera_honey_pool, dex: Dex::KodiakV3, fee_bps: 30, token0: a.bera_token, token1: a.honey_token },
            sell_pool: Pool { address: a.bex_bera_honey,  dex: Dex::Bex,      fee_bps: 30, token0: a.bera_token, token1: a.honey_token },
            flash_source: FlashSource::HoneyUsdc, min_spread_bps: 75, max_size_usd: Some(200_000),
        },
        // ── Tier 3 — BrownFi ──────────────────────────────────────────────
        ArbPair {
            name: "iBGT/HONEY".into(), tier: 3,
            buy_pool:  Pool { address: a.ibgt_honey_pool, dex: Dex::KodiakV3, fee_bps: 30, token0: a.ibgt_token,  token1: a.honey_token },
            sell_pool: Pool { address: a.brownfi_pool,    dex: Dex::BrownFi,  fee_bps: 20, token0: a.ibgt_token,  token1: a.honey_token },
            flash_source: FlashSource::HoneyUsdc, min_spread_bps: 85, max_size_usd: Some(100_000),
        },
    ]
}

fn build_three_hop_routes(a: &Addresses) -> Vec<ThreeHopRoute> {
    vec![
        ThreeHopRoute {
            name: "HONEY→USDC→WETH→HONEY".into(), tier: 1,
            // Grey Paper §7: first leg is KodiakV3, not WooFi
            pool_a: Pool { address: a.honey_usdc_pool, dex: Dex::KodiakV3, fee_bps: 5,  token0: a.honey_token, token1: a.usdc_token },
            pool_b: Pool { address: a.weth_usdc_pool,  dex: Dex::KodiakV3, fee_bps: 5,  token0: a.usdc_token,  token1: a.weth_token },
            pool_c: Pool { address: a.honey_weth_pool, dex: Dex::BrownFi,  fee_bps: 20, token0: a.weth_token,  token1: a.honey_token },
            flash_source: FlashSource::HoneyUsdc,
        },
        ThreeHopRoute {
            name: "HONEY→BERA→USDC→HONEY".into(), tier: 2,
            pool_a: Pool { address: a.bera_honey_pool, dex: Dex::KodiakV3, fee_bps: 30, token0: a.honey_token, token1: a.bera_token },
            pool_b: Pool { address: a.bera_usdc_pool,  dex: Dex::KodiakV2, fee_bps: 30, token0: a.bera_token,  token1: a.usdc_token },
            pool_c: Pool { address: a.woofi_woo_pp,    dex: Dex::WooFi,    fee_bps: 10, token0: a.usdc_token,  token1: a.honey_token },
            flash_source: FlashSource::HoneyUsdc,
            tier: 2,
        },
    ]
}

sol! {
    event ArbExecuted(
        string  indexed arbType,
        address indexed flashPool,
        uint256         flashAmount,
        uint256         netProfit,
        uint256         timestamp
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Main
// ─────────────────────────────────────────────────────────────────────────────

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_env("RUST_LOG")
                .unwrap_or_else(|_| EnvFilter::new("info,shrike=debug")),
        )
        .init();

    dotenvy::dotenv().ok();
    info!("SHRIKE v2.3 starting");

    let api_token = std::env::var("API_TOKEN")
        .expect("API_TOKEN must be set in .env (see .env.example)");

    let addrs  = Addresses::from_env()?;
    let params = Arc::new(RwLock::new(BotParams::from_env()?));

    // H7: connect IPC-first (BERA_IPC_PATH), falling back to BERA_WS_URL — the
    // co-located IPC socket is ~0.1 ms vs ~1–5 ms for WS and wins inclusion races.
    let provider = Arc::new(node::connection::connect().await?);
    info!("Provider connected (IPC-first, WS fallback)");

    let chain_id: u64 = std::env::var("CHAIN_ID")
        .map_err(|_| eyre::eyre!("CHAIN_ID not set"))?
        .parse()
        .map_err(|_| eyre::eyre!("CHAIN_ID must be a valid u64"))?;
    let node_chain_id = provider.get_chain_id().await?;
    eyre::ensure!(
        node_chain_id == chain_id,
        "Chain ID mismatch: node={node_chain_id} config={chain_id}"
    );
    info!(chain_id, "Chain ID verified");

    let secret: SecretString = SecretString::new(
        std::env::var("BOT_PRIVATE_KEY")
            .map_err(|_| eyre::eyre!("BOT_PRIVATE_KEY not set"))?,
    );
    let pk: PrivateKeySigner = secret.expose_secret().parse()?;
    let presign_engine = Arc::new(PreSignEngine::new(pk, chain_id, addrs.arb_contract));

    // ── Nonce counter — seeded at startup, incremented atomically ────────────
    // Fixes the concurrent nonce race where two tasks both called
    // get_transaction_count() and received the same pending nonce.
    let caller = presign_engine.signer_address();
    let initial_nonce = provider
        .get_transaction_count(caller)
        .await
        .map_err(|e| eyre::eyre!("Failed to fetch initial nonce: {e}"))?;
    let nonce_counter: Arc<AtomicU64> = Arc::new(AtomicU64::new(initial_nonce));
    info!(nonce = initial_nonce, "Nonce counter seeded");

    // ── Pool state — composite key (pool_addr, token0, token1) ──────────────
    // Fixes WooFi key collision: all three WooFi sell pools share
    // woofi_woo_pp as address but each has distinct token pairs.
    let pool_state: Arc<DashMap<PoolKey, PoolState>> = Arc::new(DashMap::new());

    let bot_paused       = Arc::new(AtomicBool::new(false));
    let simulator        = Arc::new(RevmSimulator::new(
        Arc::clone(&provider) as Arc<dyn alloy::providers::Provider + Send + Sync>,
    ));
    let builder_tracker  = Arc::new(BuilderTracker::new());
    let access_list_cache = Arc::new(AccessListCache::new());
    let bgt_state        = Arc::new(BgtAlertState::new());
    let daily_loss_wei: Arc<std::sync::Mutex<U256>> = Arc::new(std::sync::Mutex::new(U256::ZERO));

    // Telegram creds — validated once at startup, then passed explicitly to
    // every alert producer (C6). Never re-read from env in library code.
    let tg_token   = std::env::var("TELEGRAM_BOT_TOKEN")
        .map_err(|_| eyre::eyre!("TELEGRAM_BOT_TOKEN not set"))?;
    let tg_chat_id = std::env::var("TELEGRAM_CHAT_ID")
        .map_err(|_| eyre::eyre!("TELEGRAM_CHAT_ID not set"))?;

    let db_path        = std::env::var("STATE_DB_PATH").unwrap_or_else(|_| "shrike_state.db".into());
    let revert_tracker = Arc::new(RevertTracker::new(Some(&db_path)));
    let gas_budget     = Arc::new(GasBudget::new(
        params.read().daily_gas_budget_gwei,
        tg_token.clone(),
        tg_chat_id.clone(),
    ));
    let trade_semaphore = Arc::new(Semaphore::new(params.read().max_concurrent_trades));

    // GAS_COST_HONEY_WEI default: 0.0005 HONEY (was 0.5 HONEY — 1000× too high)
    // At 1 gwei base fee and 500K gas: 0.0005 BERA ≈ 0.0005 HONEY.
    let gas_cost_wei = U256::from(
        std::env::var("GAS_COST_HONEY_WEI")
            .unwrap_or_else(|_| "500000000000000".into())
            .parse::<u128>()
            .unwrap_or(500_000_000_000_000),
    );
    let min_profit = params.read().min_profit_honey_wei;
    let optimizer  = Arc::new(Optimizer::new(min_profit, gas_cost_wei));

    let pairs:  Arc<Vec<ArbPair>>       = Arc::new(build_arb_pairs(&addrs));
    let routes: Arc<Vec<ThreeHopRoute>> = Arc::new(build_three_hop_routes(&addrs));
    info!(pairs = pairs.len(), routes = routes.len(), "Pair matrix loaded");

    let watchdog = Arc::new(ChainWatchdog::new(
        Arc::clone(&bot_paused),
        Arc::clone(&revert_tracker),
        tg_token.clone(),
        tg_chat_id.clone(),
    ));
    { let w = Arc::clone(&watchdog); tokio::spawn(async move { w.run().await }); }

    {
        let gb = Arc::clone(&gas_budget);
        let dl = Arc::clone(&daily_loss_wei);
        tokio::spawn(async move {
            loop {
                let now_s            = now_ms() / 1000;
                let secs_to_midnight = 86400 - (now_s % 86400);
                tokio::time::sleep(tokio::time::Duration::from_secs(secs_to_midnight)).await;
                gb.reset_daily();
                *dl.lock().unwrap() = U256::ZERO;
                info!("Daily gas budget and loss counter reset");
            }
        });
    }

    {
        let state = ApiState {
            bot_paused: Arc::clone(&bot_paused),
            params:     Arc::clone(&params),
            api_token:  api_token.clone(),
        };
        let router = build_router(state);
        let api_port = std::env::var("API_PORT")
            .unwrap_or_else(|_| "3030".into())
            .parse::<u16>()
            .unwrap_or(3030);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", api_port)).await?;
        info!(port = api_port, "API server listening");
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, router).await {
                error!("API server error: {e}");
            }
        });
    }

    {
        let (mempool_tx, _rx) = tokio::sync::broadcast::channel(512);
        let prov = Arc::clone(&provider);
        tokio::spawn(async move {
            if let Err(e) = node::mempool::subscribe_mempool(&*prov, mempool_tx).await {
                warn!("Mempool subscription: {e}");
            }
        });
    }

    let mut block_stream = provider.subscribe_blocks().await?.into_stream();
    let mut al_built     = false;

    while let Some(block) = block_stream.next().await {
        let block_number    = block.number;
        let block_timestamp = block.timestamp;

        watchdog.record_block(block_number);

        if !al_built && params.read().use_access_lists {
            al_built = true;
            let (prov, pairs_cl, addrs_cl, cache_cl, sender) = (
                Arc::clone(&provider),
                Arc::clone(&pairs),
                addrs.clone(),
                Arc::clone(&access_list_cache),
                presign_engine.signer_address(),
            );
            tokio::spawn(async move {
                if let Err(e) = build_access_lists(&*prov, &pairs_cl, &addrs_cl, block_timestamp, &cache_cl, sender).await {
                    warn!("Access list build: {e}");
                }
            });
        }

        if bot_paused.load(Ordering::Relaxed) { continue; }
        if gas_budget.is_exhausted() {
            warn!(block = block_number, "Daily gas budget exhausted");
            continue;
        }

        {
            let loss  = *daily_loss_wei.lock().unwrap();
            let limit = params.read().max_daily_loss_honey;
            if loss >= limit {
                if !bot_paused.load(Ordering::Relaxed) {
                    bot_paused.store(true, Ordering::Relaxed);
                    error!("DAILY LOSS BREAKER: {} HONEY — auto-pausing", format_honey(loss));
                    send_alert(&watchdog.tg_token, &watchdog.tg_chat_id, &format!(
                        "🚨 SHRIKE LOSS BREAKER: {} HONEY lost today. Bot paused.",
                        format_honey(loss)
                    )).await;
                }
                continue;
            }
        }

        if block_number % 30 == 0 {
            let (prov, wallet, bgt, std_t, hi_t, state, tgt, tgc) = (
                Arc::clone(&provider),
                addrs.profit_wallet,
                addrs.ibgt_token,
                params.read().bgt_alert_threshold_wei,
                params.read().bgt_high_threshold_wei,
                Arc::clone(&bgt_state),
                tg_token.clone(),
                tg_chat_id.clone(),
            );
            tokio::spawn(async move {
                if let Err(e) = check_bgt_thresholds(&*prov, bgt, wallet, std_t, hi_t, &state, &tgt, &tgc).await {
                    warn!("BGT check: {e}");
                }
            });
        }

        if let Err(e) = refresh_pool_states(
            &*provider, &pairs, &routes, &pool_state, &addrs, block_number,
        ).await {
            warn!("Pool refresh failed: {e} — skipping block {block_number}");
            continue;
        }

        // ── 2-pool pair scan ─────────────────────────────────────────────────
        for pair in pairs.iter() {
            if revert_tracker.is_disabled(&pair.name) { continue; }

            let buy_s  = pool_state.get(&pool_key(&pair.buy_pool)).map(|v| v.clone());
            let sell_s = pool_state.get(&pool_key(&pair.sell_pool)).map(|v| v.clone());
            let (buy_s, sell_s) = match (buy_s, sell_s) { (Some(b), Some(s)) => (b, s), _ => continue };

            let spread_result: Option<SpreadResult> = if buy_s.liquidity > 0 && sell_s.liquidity > 0 {
                let q96 = U256::from(1u128 << 96);
                let (bd0, bd1) = token_depths(U256::from(buy_s.liquidity),  buy_s.sqrt_price_x96,  q96);
                let (sd0, sd1) = token_depths(U256::from(sell_s.liquidity), sell_s.sqrt_price_x96, q96);
                compute_best_spread(pair, bd0, bd1, sd0, sd1)
            } else {
                spread_from_sqrt_prices(
                    buy_s.sqrt_price_x96, sell_s.sqrt_price_x96, pair.min_spread_bps,
                ).map(|(bps, buy_first)| SpreadResult {
                    pair_name:  pair.name.clone(),
                    spread_bps: bps,
                    buy_first,
                    buy_price:  0.0,
                    sell_price: 0.0,
                })
            };

            let spread = match spread_result { Some(s) => s, None => continue };

            let break_even = pair.flash_source.break_even_bps();
            let trigger    = pair.flash_source.trigger_threshold_bps();
            if spread.spread_bps >= break_even && spread.spread_bps < trigger {
                let approx = match flash_source_depth(&*provider, pair.flash_source, &addrs).await {
                    Ok(d)  => d * U256::from(params.read().flash_reserve_pct as u64) / U256::from(100u64),
                    Err(e) => { warn!(pair=%pair.name, "Depth query (presign): {e}"); continue; }
                };
                let min_p     = optimizer.dynamic_min_profit(spread.spread_bps);
                let (eff_buy, eff_sell) = effective_pools(pair, spread.buy_first);
                let calldata  = build_calldata(pair, &eff_buy, &eff_sell, approx, min_p, block_timestamp, &addrs, approx, approx);
                let pse                  = Arc::clone(&presign_engine);
                let nonce_counter_presign = Arc::clone(&nonce_counter);
                let prov      = Arc::clone(&provider);
                let pname     = pair.name.clone();
                let src       = pair.flash_source;
                let sprd      = spread.spread_bps;
                let pf_gwei   = params.read().max_priority_fee_gwei;
                tokio::spawn(async move {
                    let pfw   = U256::from(pf_gwei) * U256::from(1_000_000_000u64);
                    let base  = get_base_fee(&*prov).await;
                    let mfw   = U256::from(base * 2) + pfw;
                    if let Err(e) = pse.presign_at_breakeven(&*prov, &nonce_counter_presign, &pname, calldata, src, sprd, pfw, mfw).await {
                        warn!("Pre-sign {pname}: {e}");
                    }
                });
                continue;
            }
            if spread.spread_bps < trigger { continue; }

            let permit = match trade_semaphore.clone().try_acquire_owned() {
                Ok(p) => p, Err(_) => { warn!(pair=%pair.name, "Concurrency limit"); continue; }
            };

            let (pair_c, addrs_c, prov_c, opt_c, pse_c, rt_c, gb_c, dl_c, paused_c,
                 buy_sc, sell_sc, params_c, sim_c, tracker_c, al_c, nc_c) = (
                pair.clone(), addrs.clone(), Arc::clone(&provider), Arc::clone(&optimizer),
                Arc::clone(&presign_engine), Arc::clone(&revert_tracker), Arc::clone(&gas_budget),
                Arc::clone(&daily_loss_wei), Arc::clone(&bot_paused),
                buy_s.clone(), sell_s.clone(), Arc::clone(&params),
                Arc::clone(&simulator), Arc::clone(&builder_tracker), Arc::clone(&access_list_cache),
                Arc::clone(&nonce_counter),
            );
            let max_input = match flash_source_depth(&*provider, pair.flash_source, &addrs).await {
                Ok(d)  => d * U256::from(params.read().flash_reserve_pct as u64) / U256::from(100u64),
                Err(e) => { warn!(pair=%pair.name, "Depth query: {e}"); continue; }
            };
            let quoter_addr = addrs.kodiak_v3_quoter;

            tokio::spawn(async move {
                let _permit = permit;
                execute_two_pool_arb(
                    &pair_c, &addrs_c, &*prov_c, &*opt_c, &*pse_c, &*rt_c,
                    &*gb_c, &*paused_c, dl_c, spread, buy_sc, sell_sc,
                    max_input, block_timestamp, quoter_addr,
                    params_c, sim_c, tracker_c, al_c, nc_c,
                ).await;
            });
        }

        // ── 3-hop route scan ─────────────────────────────────────────────────
        for route in routes.iter() {
            if bot_paused.load(Ordering::Relaxed) { break; }

            let sa = pool_state.get(&pool_key(&route.pool_a)).map(|v| v.clone());
            let sb = pool_state.get(&pool_key(&route.pool_b)).map(|v| v.clone());
            let sc = pool_state.get(&pool_key(&route.pool_c)).map(|v| v.clone());
            let (sa, sb, sc) = match (sa, sb, sc) { (Some(a),Some(b),Some(c)) => (a,b,c), _ => continue };

            let permit = match trade_semaphore.clone().try_acquire_owned() { Ok(p) => p, Err(_) => continue };

            let (rc, ac, prov_c, opt_c, pse_c, rt_c, gb_c, dl_c, paused_c, params_c, sim_c, tracker_c, al_c, nc_c) = (
                route.clone(), addrs.clone(), Arc::clone(&provider), Arc::clone(&optimizer),
                Arc::clone(&presign_engine), Arc::clone(&revert_tracker), Arc::clone(&gas_budget),
                Arc::clone(&daily_loss_wei), Arc::clone(&bot_paused), Arc::clone(&params),
                Arc::clone(&simulator), Arc::clone(&builder_tracker), Arc::clone(&access_list_cache),
                Arc::clone(&nonce_counter),
            );
            let quoter_addr = addrs.kodiak_v3_quoter;

            tokio::spawn(async move {
                let _permit = permit;
                execute_three_hop_arb(
                    &rc, &ac, &*prov_c, &*opt_c, &*pse_c, &*rt_c, &*gb_c,
                    &*paused_c, dl_c, sa, sb, sc, block_timestamp, quoter_addr,
                    params_c, sim_c, tracker_c, al_c, nc_c,
                ).await;
            });
        }
    }

    // Primary stream ended — attempt seamless failover to RPC_FALLBACK_URL
    // before giving up (Grey Paper §10.2 / Finding #14).
    error!("Primary block stream ended — attempting fallback reconnect");
    match node::connection::connect_fallback().await {
        Ok(_) => {
            // Fallback connected; systemd will restart us cleanly. Log and exit
            // so the process re-enters main() with the fallback provider.
            error!("Fallback provider available — restarting under systemd (RestartSec=2s)");
        }
        Err(e) => {
            error!("Fallback reconnect also failed: {e} — shutting down");
        }
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Two-Pool Arb Executor
// ─────────────────────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
async fn execute_two_pool_arb<P: Provider + Clone>(
    pair:         &ArbPair,
    addrs:        &Addresses,
    provider:     &P,
    optimizer:    &Optimizer,
    presigner:    &PreSignEngine,
    rt:           &RevertTracker,
    gas_budget:   &GasBudget,
    bot_paused:   &AtomicBool,
    daily_loss:   Arc<std::sync::Mutex<U256>>,
    spread:       SpreadResult,
    buy_state:    PoolState,
    sell_state:   PoolState,
    max_input:    U256,
    block_ts:     u64,
    quoter_addr:  Address,
    params:       Arc<RwLock<BotParams>>,
    simulator:    Arc<RevmSimulator>,
    tracker:      Arc<BuilderTracker>,
    al_cache:     Arc<AccessListCache>,
    nonce_counter: Arc<AtomicU64>,
) {
    let t0 = now_ms();
    let (eff_buy, eff_sell) = effective_pools(pair, spread.buy_first);

    let reserve_pct  = params.read().flash_reserve_pct as u64;
    let capped_input = match flash_source_depth(provider, pair.flash_source, addrs).await {
        Ok(d)  => (d * U256::from(reserve_pct) / U256::from(100u64)).min(max_input),
        Err(e) => { warn!(pair=%pair.name, "Depth query inside execute: {e} — skipping"); return; }
    };

    let q96 = U256::from(1u128 << 96);
    let (buy0, buy1)   = token_depths(U256::from(buy_state.liquidity),  buy_state.sqrt_price_x96,  q96);
    let (sell0, sell1) = token_depths(U256::from(sell_state.liquidity), sell_state.sqrt_price_x96, q96);

    let size_result = tokio::task::spawn_blocking({
        let pair_        = pair.clone();
        let eff_sell_    = eff_sell.clone();
        let sell_state_  = sell_state.clone();
        let sell_dex   = eff_sell_.dex;
        let sell_sqrtp = sell_state_.sqrt_price_x96;
        move || optimizer.find_optimal_size(&pair_, buy0, buy1, sell0, sell1, sell_dex, sell_sqrtp, capped_input)
    }).await.unwrap_or(None);

    let sr = match size_result { Some(s) => s, None => { info!(pair=%pair.name, "No profitable size"); return; } };

    if eff_buy.dex == Dex::KodiakV3 {
        let intermediate = match quote_exact_input_single(
            provider, quoter_addr, eff_buy.token0, eff_buy.token1,
            eff_buy.fee_bps as u32 * 100, sr.optimal_input,
        ).await {
            Ok(q) => q.amount_out,
            Err(e) => { warn!(pair=%pair.name, "Buy quoter: {e}"); return; }
        };
        let final_out = match quote_exact_input_single(
            provider, quoter_addr, eff_sell.token0, eff_sell.token1,
            eff_sell.fee_bps as u32 * 100, intermediate,
        ).await {
            Ok(q) => q.amount_out,
            Err(e) => { warn!(pair=%pair.name, "Sell quoter: {e}"); return; }
        };
        let flash_fee = sr.optimal_input * U256::from(pair.flash_source.fee_bps()) / U256::from(10_000u64);
        if final_out <= sr.optimal_input + flash_fee {
            info!(pair=%pair.name, "Round-trip quoter: unprofitable — skipping");
            return;
        }
    } else if eff_buy.dex == Dex::KodiakV2 {
        let intermediate = match quote_exact_input_v2(
            provider, eff_buy.address, eff_buy.token0, sr.optimal_input, eff_buy.fee_bps,
        ).await {
            Ok(q) => q.amount_out,
            Err(e) => { warn!(pair=%pair.name, "V2 buy quoter: {e}"); return; }
        };
        let final_out = if eff_sell.dex == Dex::KodiakV3 {
            match quote_exact_input_single(
                provider, quoter_addr, eff_sell.token0, eff_sell.token1,
                eff_sell.fee_bps as u32 * 100, intermediate,
            ).await {
                Ok(q) => q.amount_out,
                Err(e) => { warn!(pair=%pair.name, "V3 sell quoter: {e}"); return; }
            }
        } else {
            intermediate
        };
        let flash_fee = sr.optimal_input * U256::from(pair.flash_source.fee_bps()) / U256::from(10_000u64);
        if final_out <= sr.optimal_input + flash_fee {
            info!(pair=%pair.name, "V2 round-trip quoter: unprofitable — skipping");
            return;
        }
    }

    let min_profit = params.read().min_profit_honey_wei;
    let calldata   = build_calldata(pair, &eff_buy, &eff_sell, sr.optimal_input, min_profit, block_ts, addrs, sr.expected_buy_out, sr.expected_sell_out);

    let caller = presigner.signer_address();
    match simulator.simulate(caller, addrs.arb_contract, calldata.clone(), ARB_GAS_LIMIT_SIM).await {
        Ok((true, _, gas_used)) => info!(pair=%pair.name, gas_used, "Sim passed"),
        Ok((false, revert_data, _)) => {
            warn!(pair=%pair.name, ?revert_data, "Sim reverted — aborting");
            rt.record_revert(&pair.name);
            return;
        }
        Err(e) => { warn!(pair=%pair.name, "Sim error — aborting: {e}"); return; }
    }

    let pf_gwei = params.read().max_priority_fee_gwei;
    let use_al  = params.read().use_access_lists;
    // H6: a presigned tx embeds a fixed nonce. Only use it if we can atomically
    // claim that exact nonce from the shared counter — this stops a concurrent
    // live `sign_tx` (which `fetch_add`s) from minting a second tx with the same
    // nonce. If the claim fails (counter already advanced), fall through to live
    // signing, which claims its own nonce.
    let cur_nonce = nonce_counter.load(Ordering::SeqCst);
    let presigned = presigner.get_presigned(&pair.name, cur_nonce).filter(|_| {
        nonce_counter
            .compare_exchange(cur_nonce, cur_nonce + 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    });
    let raw_tx = if let Some(pre) = presigned {
        info!(pair=%pair.name, nonce=cur_nonce, "Using pre-signed tx (nonce claimed)");
        pre.signed_bytes
    } else {
        let al     = if use_al { al_cache.get(&pair.name) } else { None };
        let base_f = get_base_fee(provider).await;
        match sign_tx(provider, calldata, addrs.arb_contract, pf_gwei, base_f, al, presigner, ARB_GAS_LIMIT_2HOP, &nonce_counter).await {
            Ok(r)  => r,
            Err(e) => { error!("Sign: {e}"); return; }
        }
    };

    rt.record_attempt(&pair.name);
    let tx_hash = match submit_transaction(provider, raw_tx).await {
        Ok(h)  => h,
        Err(e) => {
            error!(pair=%pair.name, "Broadcast: {e}");
            // Resync nonce on broadcast failure (tx was not mined)
            if let Ok(on_chain) = provider.get_transaction_count(caller).await {
                nonce_counter.store(on_chain, Ordering::SeqCst);
            }
            return;
        }
    };
    info!(pair=%pair.name, ?tx_hash, "Tx broadcast");

    match wait_for_receipt(provider, tx_hash, addrs.arb_contract).await {
        Ok((success, gas_used, profit, gas_cost_wei)) => {
            let latency = now_ms() - t0;
            // Resync nonce from chain after tx is mined (success or revert)
            if let Ok(on_chain) = provider.get_transaction_count(caller).await {
                nonce_counter.store(on_chain, Ordering::SeqCst);
            }
            if success {
                info!(pair=%pair.name, profit=%format_honey(profit.unwrap_or(U256::ZERO)),
                      gas_used, latency_ms=latency, "✅ ARB CONFIRMED");
                tracker.record_success("local_node");
            } else {
                rt.record_revert(&pair.name);
                // H1: a reverted arb still burns gas — record it as realized loss
                // so the daily-loss circuit breaker in the block loop can fire.
                {
                    let mut dl = daily_loss.lock().unwrap();
                    *dl += gas_cost_wei;
                }
                warn!(pair=%pair.name, gas_used,
                      loss=%format_honey(gas_cost_wei),
                      revert_rate=%rt.revert_rate(&pair.name), "❌ TX REVERTED");
                tracker.record_failure("local_node");
            }
            gas_budget.record_spend(gas_used * pf_gwei).await;
        }
        Err(e) => warn!(pair=%pair.name, "Receipt: {e}"),
    }

    let _ = bot_paused;
}

// ─────────────────────────────────────────────────────────────────────────────
// Three-Hop Arb Executor
// ─────────────────────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
async fn execute_three_hop_arb<P: Provider + Clone>(
    route:        &ThreeHopRoute,
    addrs:        &Addresses,
    provider:     &P,
    optimizer:    &Optimizer,
    presigner:    &PreSignEngine,
    rt:           &RevertTracker,
    gas_budget:   &GasBudget,
    bot_paused:   &AtomicBool,
    daily_loss:   Arc<std::sync::Mutex<U256>>,
    sa: PoolState, sb: PoolState, sc: PoolState,
    block_ts:     u64,
    quoter_addr:  Address,
    params:       Arc<RwLock<BotParams>>,
    simulator:    Arc<RevmSimulator>,
    tracker:      Arc<BuilderTracker>,
    al_cache:     Arc<AccessListCache>,
    nonce_counter: Arc<AtomicU64>,
) {
    if bot_paused.load(Ordering::Relaxed) { return; }
    if rt.is_disabled(&route.name) { return; }

    let max_input = match flash_source_depth(provider, route.flash_source, addrs).await {
        Ok(d)  => d * U256::from(params.read().flash_reserve_pct as u64) / U256::from(100u64),
        Err(e) => { warn!(route=%route.name, "Depth query (3-hop): {e} — skipping"); return; }
    };
    let q96 = U256::from(1u128 << 96);
    let (a0,a1) = token_depths(U256::from(sa.liquidity), sa.sqrt_price_x96, q96);
    let (b0,b1) = token_depths(U256::from(sb.liquidity), sb.sqrt_price_x96, q96);
    let (c0,c1) = token_depths(U256::from(sc.liquidity), sc.sqrt_price_x96, q96);

    let route_ = route.clone();
    let sr = match tokio::task::spawn_blocking(move || {
        optimizer.find_optimal_size_3hop(&route_, a0, a1, b0, b1, c0, c1, max_input)
    }).await.unwrap_or(None) {
        Some(s) => s, None => return,
    };

    let quote = quote_three_hop(
        provider, quoter_addr,
        route.pool_a.token0,
        route.pool_a.token1,
        route.pool_b.token1,
        route.pool_c.token1,
        route.pool_a.fee_bps as u32 * 100,
        route.pool_b.fee_bps as u32 * 100,
        route.pool_c.fee_bps as u32 * 100,
        sr.optimal_input,
    ).await;

    match quote {
        Ok(q) if q.amount_out <= sr.optimal_input => return,
        Err(e) => warn!(route=%route.name, "3-hop quoter: {e}"),
        _ => {}
    }

    let min_profit = params.read().min_profit_honey_wei;
    let flash_pool  = flash_pool_addr(&sr.flash_source, addrs);

    // Explicit token path: A = start, B = after poolA, C = after poolB
    let token_a = route.pool_a.token0;
    let token_b = route.pool_a.token1;
    let token_c = route.pool_b.token1;

    let calldata = builder::build_three_hop_calldata(
        flash_pool, sr.optimal_input,
        route.pool_a.address, route.pool_b.address, route.pool_c.address,
        &route.pool_a.dex, &route.pool_b.dex, &route.pool_c.dex,
        route.pool_a.fee_bps, route.pool_b.fee_bps, route.pool_c.fee_bps,
        token_a, token_b, token_c,
        min_profit, block_ts,
        sr.expected_buy_out,           // hop A expected output (Finding #11)
        sr.expected_sell_out,          // hop B expected output (conservative approx)
        sr.optimal_input + sr.estimated_profit, // hop C expected output
    );

    let caller = presigner.signer_address();
    match simulator.simulate(caller, addrs.arb_contract, calldata.clone(), ARB_GAS_LIMIT_SIM).await {
        Ok((true, _, gas_used)) => info!(route=%route.name, gas_used, "3-hop sim passed"),
        Ok((false, revert_data, _)) => {
            warn!(route=%route.name, ?revert_data, "3-hop sim reverted — aborting");
            rt.record_revert(&route.name);
            return;
        }
        Err(e) => { warn!(route=%route.name, "3-hop sim error — aborting: {e}"); return; }
    }

    let pf_gwei = params.read().max_priority_fee_gwei;
    let base_f  = get_base_fee(provider).await;
    let al      = if params.read().use_access_lists { al_cache.get(&route.name) } else { None };

    let raw_tx = match sign_tx(provider, calldata, addrs.arb_contract, pf_gwei, base_f, al, presigner, ARB_GAS_LIMIT_3HOP, &nonce_counter).await {
        Ok(r)  => r,
        Err(e) => { error!("3-hop sign: {e}"); return; }
    };

    rt.record_attempt(&route.name);
    let tx_hash = match submit_transaction(provider, raw_tx).await {
        Ok(h)  => h,
        Err(e) => {
            error!(route=%route.name, "3-hop broadcast: {e}");
            if let Ok(on_chain) = provider.get_transaction_count(caller).await {
                nonce_counter.store(on_chain, Ordering::SeqCst);
            }
            return;
        }
    };
    info!(route=%route.name, ?tx_hash, "3-hop tx broadcast");

    match wait_for_receipt(provider, tx_hash, addrs.arb_contract).await {
        Ok((success, gas_used, profit, gas_cost_wei)) => {
            if let Ok(on_chain) = provider.get_transaction_count(caller).await {
                nonce_counter.store(on_chain, Ordering::SeqCst);
            }
            if success {
                info!(route=%route.name, profit=%format_honey(profit.unwrap_or(U256::ZERO)),
                      gas_used, "✅ 3-HOP CONFIRMED");
                tracker.record_success("local_node");
            } else {
                rt.record_revert(&route.name);
                // H1: record reverted-tx gas as realized loss for the breaker.
                {
                    let mut dl = daily_loss.lock().unwrap();
                    *dl += gas_cost_wei;
                }
                warn!(route=%route.name, gas_used, loss=%format_honey(gas_cost_wei), "❌ 3-HOP REVERTED");
                tracker.record_failure("local_node");
            }
            gas_budget.record_spend(gas_used * pf_gwei).await;
        }
        Err(e) => warn!(route=%route.name, "3-hop receipt: {e}"),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Pool state refresh — dex-aware, composite key, includes route pools
// ─────────────────────────────────────────────────────────────────────────────

async fn refresh_pool_states<P: Provider + Clone>(
    provider:     &P,
    pairs:        &[ArbPair],
    routes:       &[ThreeHopRoute],
    states:       &DashMap<PoolKey, PoolState>,
    addrs:        &Addresses,
    block_number: u64,
) -> Result<()> {
    // Collect unique (address, dex, fee, token0, token1) entries from both
    // pairs and route pools. The composite key prevents WooFi key collisions.
    let mut pools: Vec<(Address, Dex, u64, Address, Address)> = vec![];

    for pair in pairs {
        pools.push((pair.buy_pool.address,  pair.buy_pool.dex.clone(),  pair.buy_pool.fee_bps,  pair.buy_pool.token0,  pair.buy_pool.token1));
        pools.push((pair.sell_pool.address, pair.sell_pool.dex.clone(), pair.sell_pool.fee_bps, pair.sell_pool.token0, pair.sell_pool.token1));
    }
    // Include route pools — they may not appear in any 2-pool pair
    // (e.g. weth_usdc_pool only appears in the HONEY→USDC→WETH→HONEY route)
    for route in routes {
        pools.push((route.pool_a.address, route.pool_a.dex.clone(), route.pool_a.fee_bps, route.pool_a.token0, route.pool_a.token1));
        pools.push((route.pool_b.address, route.pool_b.dex.clone(), route.pool_b.fee_bps, route.pool_b.token0, route.pool_b.token1));
        pools.push((route.pool_c.address, route.pool_c.dex.clone(), route.pool_c.fee_bps, route.pool_c.token0, route.pool_c.token1));
    }

    // Dedup by composite key (addr, token0, token1) — preserves distinct WooFi entries
    pools.sort_by_key(|(a, _, _, t0, t1)| (*a, *t0, *t1));
    pools.dedup_by_key(|(a, _, _, t0, t1)| (*a, *t0, *t1));

    // M1: overlap every per-pool read concurrently instead of awaiting them in
    // sequence. `join_all` drives all the futures on this task at once, turning
    // ~2N sequential RPC round-trips (50–150 ms/block) into one concurrent burst
    // bounded by the slowest single call. Inserts land in the concurrent DashMap.
    let bex_vault = std::env::var("BEX_VAULT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(feeds::bex::BEX_VAULT_SENTINEL);

    let tasks = pools.into_iter().map(|(pool_addr, dex, fee_bps, token0, token1)| {
        let key: PoolKey = (pool_addr, token0, token1);
        async move {
            match dex {
                Dex::KodiakV3 => {
                    if let Ok((sqrt_price, tick, liquidity)) = fetch_v3_slot0(provider, pool_addr).await {
                        states.insert(key, PoolState {
                            sqrt_price_x96:   sqrt_price,
                            tick,
                            liquidity,
                            fee:              fee_bps as u32 * 100,
                            updated_at_block: block_number,
                        });
                    }
                }
                Dex::KodiakV2 => {
                    if let Ok(state) = feeds::kodiak_v2::update_v2_pool_state(provider, pool_addr, block_number).await {
                        states.insert(key, state);
                    }
                }
                Dex::Bex => {
                    // pool_addr encodes the Balancer poolId as bytes32 (H5 plumbing)
                    let pool_id_bytes: [u8; 32] = {
                        let mut b = [0u8; 32];
                        b[..20].copy_from_slice(pool_addr.as_ref());
                        b
                    };
                    let pool_id = alloy::primitives::FixedBytes::<32>::from(pool_id_bytes);
                    if let Ok(state) = feeds::bex::update_bex_pool_state(
                        provider, pool_id, token0, token1, bex_vault, block_number,
                    ).await {
                        states.insert(key, state);
                    }
                }
                Dex::WooFi => {
                    if let Ok(state) = feeds::woofi::update_woofi_pool_state(
                        provider, pool_addr, token0, token1, block_number,
                    ).await {
                        states.insert(key, state);
                    }
                }
                Dex::BrownFi => {
                    if let Ok(state) = feeds::brownfi::update_brownfi_pool_state(provider, pool_addr, block_number).await {
                        states.insert(key, state);
                    }
                }
            }
        }
    });

    futures_util::future::join_all(tasks).await;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────

async fn fetch_v3_slot0<P: Provider + Clone>(provider: &P, pool: Address) -> Result<(U256, i32, u128)> {
    use alloy::sol;
    sol! {
        interface IPool {
            function slot0() external view returns (uint160,int24,uint16,uint16,uint16,uint8,bool);
            function liquidity() external view returns (uint128);
        }
    }
    let c  = IPool::new(pool, provider.clone());
    let s0 = c.slot0().call().await?;
    let lq = c.liquidity().call().await?;
    Ok((U256::from(s0.0.to::<u128>()), s0.1, lq._0))
}

fn token_depths(liquidity: U256, sqrt_price_x96: U256, q96: U256) -> (U256, U256) {
    if sqrt_price_x96.is_zero() || liquidity.is_zero() {
        return (U256::ZERO, U256::ZERO);
    }
    let d0 = liquidity.saturating_mul(q96).checked_div(sqrt_price_x96).unwrap_or(U256::ZERO);
    let d1 = liquidity.saturating_mul(sqrt_price_x96).checked_div(q96).unwrap_or(U256::ZERO);
    (d0, d1)
}

fn effective_pools(pair: &ArbPair, buy_first: bool) -> (Pool, Pool) {
    if buy_first {
        (pair.buy_pool.clone(), pair.sell_pool.clone())
    } else {
        (pair.sell_pool.clone(), pair.buy_pool.clone())
    }
}

/// Derive the token borrowed from the flash pool for a given flash source.
fn flash_token(source: &FlashSource, addrs: &Addresses) -> Address {
    match source {
        FlashSource::HoneyUsdc => addrs.honey_token,
        FlashSource::HoneyWeth => addrs.honey_token,
        FlashSource::WbtcHoney => addrs.wbtc_token,
    }
}

/// Derive the intermediate token (output of buy, input of sell).
/// It is the token in the effective buy pool that is NOT the flash token.
fn mid_token(ft: Address, eff_buy: &Pool) -> Address {
    if eff_buy.token0 == ft { eff_buy.token1 } else { eff_buy.token0 }
}

fn build_calldata(
    pair:             &ArbPair,
    eff_buy:          &Pool,
    eff_sell:         &Pool,
    flash_amount:     U256,
    min_profit:       U256,
    block_ts:         u64,
    addrs:            &Addresses,
    expected_buy_out: U256,    // Finding #11: optimizer estimate for buy leg
    expected_sell_out: U256,   // Finding #11: optimizer estimate for sell leg
) -> Bytes {
    let ft = flash_token(&pair.flash_source, addrs);
    let mt = mid_token(ft, eff_buy);

    builder::build_two_pool_calldata(
        flash_pool_addr(&pair.flash_source, addrs),
        flash_amount,
        eff_buy.address,
        eff_sell.address,
        &eff_buy.dex,
        &eff_sell.dex,
        eff_buy.fee_bps,
        eff_sell.fee_bps,
        ft,
        mt,
        min_profit,
        block_ts,
        expected_buy_out,
        expected_sell_out,
    )
}

async fn get_base_fee<P: Provider + Clone>(provider: &P) -> u128 {
    provider
        .get_block(BlockNumberOrTag::Latest).await.ok().flatten()
        .and_then(|b| b.header.base_fee_per_gas)
        .unwrap_or(1_000_000_000u128)
}

/// Sign a transaction, obtaining the nonce from the shared AtomicU64 counter.
/// fetch_add ensures two concurrent tasks always get distinct nonces.
async fn sign_tx<P: Provider + Clone>(
    provider:     &P,
    calldata:     Bytes,
    to:           Address,
    pf_gwei:      u64,
    base_fee:     u128,
    access_list:  Option<alloy::rpc::types::AccessList>,
    presigner:    &PreSignEngine,
    gas_limit:    u64,
    nonce_counter: &AtomicU64,
) -> Result<Bytes> {
    use alloy::network::TransactionBuilder;

    // fetch_add atomically claims the next nonce — concurrent tasks get unique values.
    let nonce   = nonce_counter.fetch_add(1, Ordering::SeqCst);
    let pf_wei  = pf_gwei as u128 * 1_000_000_000;
    let max_fee = base_fee * 2 + pf_wei;
    let chain_id = presigner.chain_id();

    let mut tx = alloy::rpc::types::TransactionRequest::default()
        .with_to(to)
        .with_input(calldata)
        .with_nonce(nonce)
        .with_chain_id(chain_id)
        .with_max_priority_fee_per_gas(pf_wei)
        .with_max_fee_per_gas(max_fee)
        .with_gas_limit(gas_limit);

    if let Some(al) = access_list { tx = tx.with_access_list(al); }

    let signed = presigner.wallet().sign_transaction_builder(tx).await?.encoded_2718();
    Ok(signed.into())
}

async fn wait_for_receipt<P: Provider + Clone>(
    provider:     &P,
    hash:         alloy::primitives::TxHash,
    arb_contract: Address,
) -> Result<(bool, u64, Option<U256>, U256)> {
    use alloy::providers::PendingTransactionConfig;
    let receipt = tokio::time::timeout(
        tokio::time::Duration::from_secs(60),
        provider
            .watch_pending_transaction(PendingTransactionConfig::new(hash))
            .await?
            .get_receipt(),
    ).await
    .map_err(|_| eyre::eyre!("Receipt timeout after 60s"))??;

    let success  = receipt.status();
    let gas_used = receipt.gas_used;

    // Realized gas cost in wei — used to feed the daily-loss breaker (H1).
    let gas_cost_wei = U256::from(gas_used) * U256::from(receipt.effective_gas_price);

    let net_profit = if success {
        receipt.logs().iter()
            .filter(|l| l.address() == arb_contract)
            .find_map(|l| {
                let d = l.data().data.as_ref();
                if d.len() >= 64 { Some(U256::from_be_slice(&d[32..64])) } else { None }
            })
    } else { None };

    Ok((success, gas_used, net_profit, gas_cost_wei))
}

fn flash_pool_addr(source: &FlashSource, addrs: &Addresses) -> Address {
    match source {
        FlashSource::HoneyUsdc => addrs.honey_usdc_pool,
        FlashSource::HoneyWeth => addrs.honey_weth_pool,
        FlashSource::WbtcHoney => addrs.wbtc_honey_pool,
    }
}


fn format_honey(wei: U256) -> String {
    let d  = U256::from(10u64.pow(18));
    let w  = wei / d;
    let fr = (wei % d).to::<u64>() / 10u64.pow(14);
    format!("{w}.{fr:04}")
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

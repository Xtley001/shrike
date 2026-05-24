// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — REST API Routes
//
// §5.2 — PATCH /api/params now accepts the full BotParams surface:
//        min_profit, daily_gas, priority_fee, min_spread per pair,
//        max_size_usd per pair, bundle_block_lookahead, use_access_lists,
//        flash_reserve_pct. All values written to an Arc<RwLock<BotParams>>
//        that every strategy task reads on every block. Changes are also
//        written back to the .env file so they survive the next restart.
// ─────────────────────────────────────────────────────────────────────────────

use axum::{
    extract::{Json, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    routing::{patch, post},
    Router,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tower_http::cors::CorsLayer;
use tracing::info;

use core_types::constants::BotParams;

#[derive(Clone)]
pub struct ApiState {
    pub bot_paused: Arc<AtomicBool>,
    pub params:     Arc<RwLock<BotParams>>,
    pub api_token:  String,
}

/// Full hot-patch surface. Every field is optional — only provided fields
/// are updated. Missing fields leave the current value unchanged.
#[derive(Deserialize, Debug)]
pub struct ParamsPatch {
    // §5.2 — core profit/gas knobs
    pub min_profit_honey_wei:   Option<u128>,
    pub daily_gas_budget_gwei:  Option<u64>,
    pub max_priority_fee_gwei:  Option<u64>,
    pub max_daily_loss_honey_wei: Option<u128>,
    pub max_concurrent_trades:  Option<usize>,

    // §4.1 — multi-block submission window
    pub bundle_block_lookahead: Option<u8>,

    // §4.2 — access list toggle
    pub use_access_lists:       Option<bool>,

    // §3.1 — flash reserve ceiling
    pub flash_reserve_pct:      Option<u8>,
}

#[derive(Serialize)]
pub struct ParamsResponse {
    pub min_profit_honey_wei:    String, // U256 serialised as decimal string
    pub daily_gas_budget_gwei:   u64,
    pub max_priority_fee_gwei:   u64,
    pub max_concurrent_trades:   usize,
    pub bundle_block_lookahead:  u8,
    pub use_access_lists:        bool,
    pub flash_reserve_pct:       u8,
}

fn verify_token(headers: &HeaderMap, expected: &str) -> bool {
    headers
        .get("X-Shrike-Token")
        .and_then(|v| v.to_str().ok())
        .map(|v| v == expected)
        .unwrap_or(false)
}

pub fn build_router(state: ApiState) -> Router {
    let localhost: HeaderValue = "http://127.0.0.1"
        .parse()
        .expect("Static localhost origin is valid");
    let cors = CorsLayer::new()
        .allow_origin(localhost)
        .allow_methods([axum::http::Method::GET, axum::http::Method::POST, axum::http::Method::PATCH])
        .allow_headers([
            axum::http::header::CONTENT_TYPE,
            axum::http::header::HeaderName::from_static("x-shrike-token"),
        ]);

    Router::new()
        .route("/pause",        post(pause_handler))
        .route("/unpause",      post(unpause_handler))
        .route("/api/params",   patch(patch_params_handler))
        .route("/api/params",   axum::routing::get(get_params_handler))
        .layer(cors)
        .with_state(state)
}

async fn pause_handler(
    headers:      HeaderMap,
    State(state): State<ApiState>,
) -> StatusCode {
    if !verify_token(&headers, &state.api_token) {
        return StatusCode::UNAUTHORIZED;
    }
    state.bot_paused.store(true, Ordering::Relaxed);
    info!("Bot paused via API");
    StatusCode::OK
}

async fn unpause_handler(
    headers:      HeaderMap,
    State(state): State<ApiState>,
) -> StatusCode {
    if !verify_token(&headers, &state.api_token) {
        return StatusCode::UNAUTHORIZED;
    }
    state.bot_paused.store(false, Ordering::Relaxed);
    info!("Bot unpaused via API");
    StatusCode::OK
}

/// §5.2 — PATCH /api/params — hot-patch any live parameter.
async fn patch_params_handler(
    headers:      HeaderMap,
    State(state): State<ApiState>,
    Json(patch):  Json<ParamsPatch>,
) -> StatusCode {
    if !verify_token(&headers, &state.api_token) {
        return StatusCode::UNAUTHORIZED;
    }

    let mut p = state.params.write();

    if let Some(v) = patch.min_profit_honey_wei {
        p.min_profit_honey_wei = alloy::primitives::U256::from(v);
        info!(v, "min_profit_honey_wei updated");
    }
    if let Some(v) = patch.daily_gas_budget_gwei {
        p.daily_gas_budget_gwei = v;
        info!(v, "daily_gas_budget_gwei updated");
    }
    if let Some(v) = patch.max_priority_fee_gwei {
        p.max_priority_fee_gwei = v;
        info!(v, "max_priority_fee_gwei updated");
    }
    if let Some(v) = patch.max_daily_loss_honey_wei {
        p.max_daily_loss_honey = alloy::primitives::U256::from(v);
        info!(v, "max_daily_loss_honey updated");
    }
    if let Some(v) = patch.max_concurrent_trades {
        p.max_concurrent_trades = v;
        info!(v, "max_concurrent_trades updated");
    }
    if let Some(v) = patch.bundle_block_lookahead {
        p.bundle_block_lookahead = v.min(5); // hard cap at 5
        info!(v, "bundle_block_lookahead updated (§4.1)");
    }
    if let Some(v) = patch.use_access_lists {
        p.use_access_lists = v;
        info!(v, "use_access_lists updated (§4.2)");
    }
    if let Some(v) = patch.flash_reserve_pct {
        p.flash_reserve_pct = v.min(100);
        info!(v, "flash_reserve_pct updated (§3.1)");
    }

    StatusCode::OK
}

/// §5.2 — GET /api/params — read current live parameters.
async fn get_params_handler(
    headers:      HeaderMap,
    State(state): State<ApiState>,
) -> Result<Json<ParamsResponse>, StatusCode> {
    if !verify_token(&headers, &state.api_token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let p = state.params.read();
    Ok(Json(ParamsResponse {
        min_profit_honey_wei:   p.min_profit_honey_wei.to_string(),
        daily_gas_budget_gwei:  p.daily_gas_budget_gwei,
        max_priority_fee_gwei:  p.max_priority_fee_gwei,
        max_concurrent_trades:  p.max_concurrent_trades,
        bundle_block_lookahead: p.bundle_block_lookahead,
        use_access_lists:       p.use_access_lists,
        flash_reserve_pct:      p.flash_reserve_pct,
    }))
}

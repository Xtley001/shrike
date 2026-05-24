// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Spread Calculator
// Checks both A→B and B→A directions. Best direction wins.
// ─────────────────────────────────────────────────────────────────────────────

use alloy::primitives::U256;
use core_types::types::{ArbPair, Dex};

/// Result of a spread check — includes direction
#[derive(Debug, Clone)]
pub struct SpreadResult {
    pub pair_name:   String,
    pub spread_bps:  u64,
    pub buy_first:   bool, // true = buy at pool_a / sell at pool_b; false = reversed
    pub buy_price:   f64,
    pub sell_price:  f64,
}

/// Computes the best-direction spread between two pools.
/// Returns None if spread is below the pair's min_spread_bps in both directions.
///
/// price = token_out / token_in (mid price, ignoring fee for comparison)
pub fn compute_best_spread(
    pair:       &ArbPair,
    // Pool A reserves (buy_pool in ArbPair)
    a_res0:     U256,
    a_res1:     U256,
    // Pool B reserves (sell_pool in ArbPair)
    b_res0:     U256,
    b_res1:     U256,
) -> Option<SpreadResult> {
    if a_res0.is_zero() || a_res1.is_zero() ||
       b_res0.is_zero() || b_res1.is_zero()
    {
        return None;
    }

    // Mid prices (as float — only used for spread estimation, not for sizing)
    let price_a_fwd = to_f64(a_res1) / to_f64(a_res0); // token0 → token1
    let price_b_fwd = to_f64(b_res1) / to_f64(b_res0);

    // Direction 1: buy at A, sell at B
    let spread_fwd = if price_b_fwd > price_a_fwd {
        ((price_b_fwd - price_a_fwd) / price_a_fwd * 10_000.0) as u64
    } else { 0 };

    // Direction 2: buy at B, sell at A (reverse)
    let spread_rev = if price_a_fwd > price_b_fwd {
        ((price_a_fwd - price_b_fwd) / price_b_fwd * 10_000.0) as u64
    } else { 0 };

    let threshold = pair.min_spread_bps;

    match (spread_fwd >= threshold, spread_rev >= threshold) {
        (true, true) => {
            // Both directions profitable — take the wider one
            if spread_fwd >= spread_rev {
                Some(SpreadResult {
                    pair_name:  pair.name.clone(),
                    spread_bps: spread_fwd,
                    buy_first:  true,
                    buy_price:  price_a_fwd,
                    sell_price: price_b_fwd,
                })
            } else {
                Some(SpreadResult {
                    pair_name:  pair.name.clone(),
                    spread_bps: spread_rev,
                    buy_first:  false,
                    buy_price:  price_b_fwd,
                    sell_price: price_a_fwd,
                })
            }
        }
        (true, false) => Some(SpreadResult {
            pair_name:  pair.name.clone(),
            spread_bps: spread_fwd,
            buy_first:  true,
            buy_price:  price_a_fwd,
            sell_price: price_b_fwd,
        }),
        (false, true) => Some(SpreadResult {
            pair_name:  pair.name.clone(),
            spread_bps: spread_rev,
            buy_first:  false,
            buy_price:  price_b_fwd,
            sell_price: price_a_fwd,
        }),
        (false, false) => None,
    }
}

/// Check spread for V3 pools using sqrt_price_x96
pub fn spread_from_sqrt_prices(
    sqrt_a: U256,
    sqrt_b: U256,
    min_bps: u64,
) -> Option<(u64, bool)> {
    if sqrt_a.is_zero() || sqrt_b.is_zero() { return None; }

    let pa = sqrt_to_price(sqrt_a);
    let pb = sqrt_to_price(sqrt_b);

    let (spread, buy_first) = if pb > pa {
        (((pb - pa) / pa * 10_000.0) as u64, true)
    } else {
        (((pa - pb) / pb * 10_000.0) as u64, false)
    };

    if spread >= min_bps { Some((spread, buy_first)) } else { None }
}

fn to_f64(v: U256) -> f64 {
    // Safe for reserve values < 2^53
    v.to::<u128>() as f64
}

fn sqrt_to_price(sqrt_x96: U256) -> f64 {
    let q96: f64 = 2f64.powi(96);
    let s = sqrt_x96.to::<u128>() as f64;
    (s / q96).powi(2)
}

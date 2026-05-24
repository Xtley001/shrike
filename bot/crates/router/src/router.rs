use alloy::primitives::U256;
use alloy::providers::Provider;
use eyre::Result;
use core_types::{
    constants::Addresses,
    types::{ArbPair, FlashSource},
};
use shrike_depth::flash_source_depth;
use tracing::{debug, warn};

/// Select the cheapest available flash source for a given spread and required size.
/// Checks live depth before committing to a source.
/// See Grey Paper Section 4.6.
pub async fn select_flash_source(
    provider: &impl Provider,
    addrs: &Addresses,
    pair: &ArbPair,
    spread_bps: u64,
    required_size: U256,
) -> Result<Option<FlashSource>> {
    // Always try cheapest first: HONEY/USDC at 0.05%
    if spread_bps >= FlashSource::HoneyUsdc.trigger_threshold_bps() {
        match flash_source_depth(provider, FlashSource::HoneyUsdc, addrs).await {
            Ok(depth) if depth >= required_size => {
                debug!(source = "HoneyUsdc", depth = ?depth, "Flash source selected");
                return Ok(Some(FlashSource::HoneyUsdc));
            }
            Ok(depth) => {
                warn!(
                    source    = "HoneyUsdc",
                    available = ?depth,
                    required  = ?required_size,
                    "Insufficient depth, trying next source"
                );
            }
            Err(e) => warn!("HoneyUsdc depth query failed: {e}"),
        }
    }

    // HONEY/WETH fallback
    if spread_bps >= FlashSource::HoneyWeth.trigger_threshold_bps() {
        match flash_source_depth(provider, FlashSource::HoneyWeth, addrs).await {
            Ok(depth) if depth >= required_size => {
                debug!(source = "HoneyWeth", depth = ?depth, "Flash source selected");
                return Ok(Some(FlashSource::HoneyWeth));
            }
            Ok(depth) => {
                warn!(source = "HoneyWeth", available = ?depth, "Insufficient depth");
            }
            Err(e) => warn!("HoneyWeth depth query failed: {e}"),
        }
    }

    // WBTC/HONEY — only for WBTC pairs, stricter threshold
    if pair.buy_pool.token0 == addrs.wbtc_token
        || pair.buy_pool.token1 == addrs.wbtc_token
    {
        if spread_bps >= FlashSource::WbtcHoney.trigger_threshold_bps() {
            match flash_source_depth(provider, FlashSource::WbtcHoney, addrs).await {
                Ok(depth) if depth >= required_size => {
                    debug!(source = "WbtcHoney", depth = ?depth, "Flash source selected");
                    return Ok(Some(FlashSource::WbtcHoney));
                }
                Ok(depth) => {
                    warn!(source = "WbtcHoney", available = ?depth, "Insufficient depth");
                }
                Err(e) => warn!("WbtcHoney depth query failed: {e}"),
            }
        }
    }

    debug!(spread_bps, "No flash source available for opportunity");
    Ok(None)
}

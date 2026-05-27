// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Transaction Calldata Builder  v2.3 (post-audit)
// ─────────────────────────────────────────────────────────────────────────────

use alloy::{
    primitives::{Address, Bytes, U256},
    sol,
};
use core_types::types::Dex;

pub const POOL_TYPE_KODIAK_V2: u8 = 0;
pub const POOL_TYPE_KODIAK_V3: u8 = 1;
pub const POOL_TYPE_WOOFI:     u8 = 2;
pub const POOL_TYPE_BROWNFI:   u8 = 3;
pub const POOL_TYPE_BEX:       u8 = 4; // Finding #4: Balancer V2 fork — distinct pool type

pub fn dex_to_pool_type(dex: &Dex) -> u8 {
    match dex {
        Dex::KodiakV2 => POOL_TYPE_KODIAK_V2,
        Dex::KodiakV3 => POOL_TYPE_KODIAK_V3,
        Dex::WooFi    => POOL_TYPE_WOOFI,
        Dex::BrownFi  => POOL_TYPE_BROWNFI,
        Dex::Bex      => POOL_TYPE_BEX,  // Finding #4: BEX is Balancer V2, not UniV2
    }
}

sol! {
    #[allow(missing_docs)]
    interface IShrikeArb {
        struct ArbParams {
            address flashPool;
            uint256 amount0;
            uint256 amount1;
            address buyPool;
            address sellPool;
            uint8   buyPoolType;
            uint8   sellPoolType;
            uint24  buyPoolFee;
            uint24  sellPoolFee;
            uint256 minProfit;
            uint256 deadline;
            // Explicit token path — no on-chain token discovery
            address flashToken;
            address midToken;
            // Finding #11: per-leg slippage floors (0.5% for V3, 1% for WooFi/BrownFi/BEX)
            uint256 minBuyOut;
            uint256 minSellOut;
        }

        struct ThreeHopParams {
            address flashPool;
            uint256 amount0;
            uint256 amount1;
            address poolA;
            address poolB;
            address poolC;
            uint8   poolAType;
            uint8   poolBType;
            uint8   poolCType;
            uint24  poolAFee;
            uint24  poolBFee;
            uint24  poolCFee;
            uint256 minProfit;
            uint256 deadline;
            // Explicit token path
            address tokenA;
            address tokenB;
            address tokenC;
            // Finding #11: per-leg slippage floors
            uint256 minOutA;
            uint256 minOutB;
            uint256 minOutC;
        }

        function executeArb(ArbParams calldata p) external;
        function executeArb3Hop(ThreeHopParams calldata p) external;
    }
}

/// Build calldata for a standard 2-pool flash-arb.
///
/// # Token path
/// - `flash_token`: token borrowed from flash pool (and repaid at end).
///   Must be token0 of flash_pool. Derive from flash source:
///   HoneyUsdc/HoneyWeth → HONEY; WbtcHoney → WBTC.
/// - `mid_token`: intermediate token (output of buy leg, input of sell leg).
///   Derive as: the token in buy_pool that is NOT flash_token.
///
/// # Slippage floors (Finding #11)
/// `expected_buy_out` and `expected_sell_out` are the optimizer's output estimates.
/// The contract enforces per-leg minimums derived from these:
///   - V3 legs:                 expected * 995 / 1000  (0.5%)
///   - WooFi / BrownFi / BEX:  expected * 990 / 1000  (1.0%)
#[allow(clippy::too_many_arguments)]
pub fn build_two_pool_calldata(
    flash_pool:         Address,
    flash_amount:       U256,
    buy_pool:           Address,
    sell_pool:          Address,
    buy_dex:            &Dex,
    sell_dex:           &Dex,
    buy_fee_bps:        u64,
    sell_fee_bps:       u64,
    flash_token:        Address,
    mid_token:          Address,
    min_profit:         U256,
    block_timestamp:    u64,
    expected_buy_out:   U256,   // Finding #11: optimizer estimate for buy leg output
    expected_sell_out:  U256,   // Finding #11: optimizer estimate for sell leg output
) -> Bytes {
    // deadline = block_ts + 12 — 6 Berachain blocks of slack for CometBFT
    // variance. The minProfit guard provides slippage protection; the deadline
    // is purely staleness protection and 12 s is well within the window where
    // pool state hasn't moved enough to invalidate an arb.
    let deadline = U256::from(block_timestamp + 12);

    let buy_pool_fee  = v3_fee(buy_dex,  buy_fee_bps);
    let sell_pool_fee = v3_fee(sell_dex, sell_fee_bps);

    // Finding #11: derive per-leg slippage floors from optimizer estimates
    let min_buy_out  = slippage_floor(buy_dex,  expected_buy_out);
    let min_sell_out = slippage_floor(sell_dex, expected_sell_out);

    let params = IShrikeArb::ArbParams {
        flashPool:    flash_pool,
        amount0:      flash_amount,
        amount1:      U256::ZERO,
        buyPool:      buy_pool,
        sellPool:     sell_pool,
        buyPoolType:  dex_to_pool_type(buy_dex),
        sellPoolType: dex_to_pool_type(sell_dex),
        buyPoolFee:   buy_pool_fee,
        sellPoolFee:  sell_pool_fee,
        minProfit:    min_profit,
        deadline,
        flashToken:   flash_token,
        midToken:     mid_token,
        minBuyOut:    min_buy_out,
        minSellOut:   min_sell_out,
    };

    IShrikeArb::executeArbCall::new((params,)).abi_encode().into()
}

/// Build calldata for a 3-hop circular flash-arb.
///
/// # Token path
/// - `token_a`: start/end token (circular). Borrowed from flash pool, repaid at end.
/// - `token_b`: token after pool A swap.
/// - `token_c`: token after pool B swap. Pool C converts token_c back to token_a.
///
/// # Slippage floors (Finding #11)
/// Pass optimizer output estimates for each hop; floors are derived internally.
#[allow(clippy::too_many_arguments)]
pub fn build_three_hop_calldata(
    flash_pool:      Address,
    flash_amount:    U256,
    pool_a:          Address,
    pool_b:          Address,
    pool_c:          Address,
    dex_a:           &Dex,
    dex_b:           &Dex,
    dex_c:           &Dex,
    fee_a_bps:       u64,
    fee_b_bps:       u64,
    fee_c_bps:       u64,
    token_a:         Address,
    token_b:         Address,
    token_c:         Address,
    min_profit:      U256,
    block_timestamp: u64,
    expected_out_a:  U256,   // Finding #11: optimizer estimate for hop A output
    expected_out_b:  U256,   // Finding #11: optimizer estimate for hop B output
    expected_out_c:  U256,   // Finding #11: optimizer estimate for hop C output
) -> Bytes {
    let deadline = U256::from(block_timestamp + 12);

    let min_out_a = slippage_floor(dex_a, expected_out_a);
    let min_out_b = slippage_floor(dex_b, expected_out_b);
    let min_out_c = slippage_floor(dex_c, expected_out_c);

    let params = IShrikeArb::ThreeHopParams {
        flashPool:  flash_pool,
        amount0:    flash_amount,
        amount1:    U256::ZERO,
        poolA:      pool_a,
        poolB:      pool_b,
        poolC:      pool_c,
        poolAType:  dex_to_pool_type(dex_a),
        poolBType:  dex_to_pool_type(dex_b),
        poolCType:  dex_to_pool_type(dex_c),
        poolAFee:   v3_fee(dex_a, fee_a_bps),
        poolBFee:   v3_fee(dex_b, fee_b_bps),
        poolCFee:   v3_fee(dex_c, fee_c_bps),
        minProfit:  min_profit,
        deadline,
        tokenA:     token_a,
        tokenB:     token_b,
        tokenC:     token_c,
        minOutA:    min_out_a,
        minOutB:    min_out_b,
        minOutC:    min_out_c,
    };

    IShrikeArb::executeArb3HopCall::new((params,)).abi_encode().into()
}

/// Finding #11: derive per-swap slippage floor from optimizer estimate.
/// V3 (tick-based): 0.5% tolerance — tighter because pricing is exact.
/// WooFi / BrownFi / BEX: 1.0% tolerance — PMM and weighted pools have
/// slightly higher price impact variance at execution time.
fn slippage_floor(dex: &Dex, expected_out: U256) -> U256 {
    match dex {
        Dex::KodiakV3             => expected_out * U256::from(995u64) / U256::from(1000u64),
        Dex::WooFi | Dex::BrownFi
        | Dex::Bex | Dex::KodiakV2 => expected_out * U256::from(990u64) / U256::from(1000u64),
    }
}

fn v3_fee(dex: &Dex, fee_bps: u64) -> u32 {
    match dex {
        Dex::KodiakV3 => (fee_bps * 100) as u32,
        _             => 0,
    }
}

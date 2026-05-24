// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Transaction Calldata Builder  v2.3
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

pub fn dex_to_pool_type(dex: &Dex) -> u8 {
    match dex {
        Dex::KodiakV2 => POOL_TYPE_KODIAK_V2,
        Dex::KodiakV3 => POOL_TYPE_KODIAK_V3,
        Dex::WooFi    => POOL_TYPE_WOOFI,
        Dex::BrownFi  => POOL_TYPE_BROWNFI,
        Dex::Bex      => POOL_TYPE_KODIAK_V2, // BEX uses V2-style interface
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
#[allow(clippy::too_many_arguments)]
pub fn build_two_pool_calldata(
    flash_pool:      Address,
    flash_amount:    U256,
    buy_pool:        Address,
    sell_pool:       Address,
    buy_dex:         &Dex,
    sell_dex:        &Dex,
    buy_fee_bps:     u64,
    sell_fee_bps:    u64,
    flash_token:     Address,
    mid_token:       Address,
    min_profit:      U256,
    block_timestamp: u64,
) -> Bytes {
    // deadline = block_ts + 12 — 6 Berachain blocks of slack for CometBFT
    // variance. The minProfit guard provides slippage protection; the deadline
    // is purely staleness protection and 12 s is well within the window where
    // pool state hasn't moved enough to invalidate an arb.
    let deadline = U256::from(block_timestamp + 12);

    let buy_pool_fee  = v3_fee(buy_dex,  buy_fee_bps);
    let sell_pool_fee = v3_fee(sell_dex, sell_fee_bps);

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
    };

    IShrikeArb::executeArbCall::new((params,)).abi_encode().into()
}

/// Build calldata for a 3-hop circular flash-arb.
///
/// # Token path
/// - `token_a`: start/end token (circular). Borrowed from flash pool, repaid at end.
///   Typically = pool_a.token0.
/// - `token_b`: token after pool A swap. Typically = pool_a.token1.
/// - `token_c`: token after pool B swap. Typically = pool_b.token1.
///   Pool C converts token_c back to token_a.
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
) -> Bytes {
    let deadline = U256::from(block_timestamp + 12);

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
    };

    IShrikeArb::executeArb3HopCall::new((params,)).abi_encode().into()
}

fn v3_fee(dex: &Dex, fee_bps: u64) -> u32 {
    match dex {
        Dex::KodiakV3 => (fee_bps * 100) as u32,
        _             => 0,
    }
}

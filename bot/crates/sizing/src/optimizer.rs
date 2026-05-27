// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Position Sizer
// ─────────────────────────────────────────────────────────────────────────────

use alloy::primitives::U256;
use core_types::types::{ArbPair, Dex, FlashSource, SizeResult, ThreeHopRoute};

/// Constant-product AMM output for V2/V3 pools.
fn amm_output(reserve_in: U256, reserve_out: U256, amount_in: U256, fee_bps: u64) -> U256 {
    let fee_denom = U256::from(10_000u64);
    let fee_num   = U256::from(10_000u64 - fee_bps);
    let in_net    = amount_in * fee_num;
    let num       = in_net * reserve_out;
    let den       = reserve_in * fee_denom + in_net;
    if den.is_zero() { U256::ZERO } else { num / den }
}

/// WooFi PMM output — oracle-priced, approximately linear for arb sizes.
/// sqrtPriceX96 is stored in PoolState as sqrt(toAmount/fromAmount) * 2^96.
/// output = amount_in * (sqrtP >> 48)^2 >> 96, applying WooFi's 0.10% protocol fee.
/// Overflow-safe: sqrtP>>48 fits in ~U48, squared fits in ~U96.
fn woofi_linear_output(amount_in: U256, sqrt_price_x96: U256) -> U256 {
    if sqrt_price_x96.is_zero() || amount_in.is_zero() { return U256::ZERO; }
    let sp  = sqrt_price_x96 >> 48u32;
    let p   = sp * sp;
    let out = (amount_in * p) >> 96u32;
    // Apply WooFi ~0.10% protocol fee
    out * U256::from(9990u64) / U256::from(10_000u64)
}

fn two_pool_profit(
    input:              U256,
    buy_res_in:         U256,
    buy_res_out:        U256,
    buy_fee_bps:        u64,
    sell_res_in:        U256,
    sell_res_out:       U256,
    sell_fee_bps:       u64,
    sell_dex:           Dex,
    sell_sqrt_price_x96: U256,
    flash_fee_bps:      u64,
    gas_cost_wei:       U256,
) -> i128 {
    let bought = amm_output(buy_res_in, buy_res_out, input, buy_fee_bps);
    let proceeds = if sell_dex == Dex::WooFi {
        woofi_linear_output(bought, sell_sqrt_price_x96)
    } else {
        amm_output(sell_res_in, sell_res_out, bought, sell_fee_bps)
    };
    let flash_repay = input + input * U256::from(flash_fee_bps) / U256::from(10_000u64);
    let cost = flash_repay + gas_cost_wei;
    if proceeds >= cost {
        (proceeds - cost).to::<u128>() as i128
    } else {
        -((cost - proceeds).to::<u128>() as i128)
    }
}

fn three_hop_profit(
    input:   U256,
    a_in:    U256, a_out: U256, a_fee: u64,
    b_in:    U256, b_out: U256, b_fee: u64,
    c_in:    U256, c_out: U256, c_fee: u64,
    flash_fee_bps: u64,
    gas_cost_wei:  U256,
) -> i128 {
    let after_a     = amm_output(a_in, a_out, input, a_fee);
    let after_b     = amm_output(b_in, b_out, after_a, b_fee);
    let after_c     = amm_output(c_in, c_out, after_b, c_fee);
    let flash_repay = input + input * U256::from(flash_fee_bps) / U256::from(10_000u64);
    let cost        = flash_repay + gas_cost_wei;
    if after_c >= cost {
        (after_c - cost).to::<u128>() as i128
    } else {
        -((cost - after_c).to::<u128>() as i128)
    }
}

pub struct Optimizer {
    pub min_profit_wei: U256,
    pub gas_cost_wei:   U256,
}

impl Optimizer {
    pub fn new(min_profit_wei: U256, gas_cost_wei: U256) -> Self {
        Self { min_profit_wei, gas_cost_wei }
    }

    /// Find optimal flash input for a 2-pool arb.
    ///
    /// For WooFi sell legs, pass `sell_dex = Dex::WooFi` and the PoolState's
    /// `sqrt_price_x96`. WooFi uses oracle-based linear pricing — binary search
    /// on x*y=k reserves produces systematically wrong sizes for these pairs.
    /// With linear pricing the profit function is monotone, so we return `max_input`
    /// directly without binary search.
    #[allow(clippy::too_many_arguments)]
    pub fn find_optimal_size(
        &self,
        pair:                &ArbPair,
        buy_res_in:          U256,
        buy_res_out:         U256,
        sell_res_in:         U256,
        sell_res_out:        U256,
        sell_dex:            Dex,
        sell_sqrt_price_x96: U256,
        max_input:           U256,
    ) -> Option<SizeResult> {
        let flash_fee_bps = pair.flash_source.fee_bps();
        let buy_fee_bps   = pair.buy_pool.fee_bps;
        let sell_fee_bps  = pair.sell_pool.fee_bps;

        // WooFi: PMM is linear — optimal is max_input (profit grows linearly until gas dominates)
        if sell_dex == Dex::WooFi {
            let profit = two_pool_profit(
                max_input,
                buy_res_in, buy_res_out, buy_fee_bps,
                sell_res_in, sell_res_out, sell_fee_bps,
                Dex::WooFi, sell_sqrt_price_x96,
                flash_fee_bps, self.gas_cost_wei,
            );
            if profit <= 0 { return None; }
            let ep = U256::from(profit as u128);
            if ep < self.min_profit_wei { return None; }
            let expected_buy_out  = woofi_linear_output(max_input, buy_sqrt_price_x96.unwrap_or(U256::ZERO));
            let expected_sell_out = expected_buy_out + ep;
            return Some(SizeResult {
                optimal_input: max_input,
                estimated_profit: ep,
                flash_source: pair.flash_source,
                expected_buy_out,
                expected_sell_out,
            });
        }

        // AMM pools: binary search — 24 iterations gives ~1 ppm precision
        let probe = max_input / U256::from(100u64);
        if two_pool_profit(
            probe,
            buy_res_in, buy_res_out, buy_fee_bps,
            sell_res_in, sell_res_out, sell_fee_bps,
            sell_dex, sell_sqrt_price_x96,
            flash_fee_bps, self.gas_cost_wei,
        ) <= 0 { return None; }

        let mut lo = U256::from(1u64);
        let mut hi = max_input;
        for _ in 0..24 {
            if hi <= lo + U256::from(1u64) { break; }
            let mid = lo + (hi - lo) / U256::from(2u64);
            let p_mid = two_pool_profit(
                mid,
                buy_res_in, buy_res_out, buy_fee_bps,
                sell_res_in, sell_res_out, sell_fee_bps,
                sell_dex, sell_sqrt_price_x96,
                flash_fee_bps, self.gas_cost_wei,
            );
            let p_next = two_pool_profit(
                mid + U256::from(1u64),
                buy_res_in, buy_res_out, buy_fee_bps,
                sell_res_in, sell_res_out, sell_fee_bps,
                sell_dex, sell_sqrt_price_x96,
                flash_fee_bps, self.gas_cost_wei,
            );
            if p_next > p_mid { lo = mid; } else { hi = mid; }
        }

        let optimal_input = lo;
        let profit_i128 = two_pool_profit(
            optimal_input,
            buy_res_in, buy_res_out, buy_fee_bps,
            sell_res_in, sell_res_out, sell_fee_bps,
            sell_dex, sell_sqrt_price_x96,
            flash_fee_bps, self.gas_cost_wei,
        );
        if profit_i128 <= 0 { return None; }
        let estimated_profit = U256::from(profit_i128 as u128);
        if estimated_profit < self.min_profit_wei { return None; }
        let expected_buy_out  = amm_output(buy_res_in, buy_res_out, optimal_input, buy_fee_bps);
        let expected_sell_out = expected_buy_out + estimated_profit;
        Some(SizeResult {
            optimal_input,
            estimated_profit,
            flash_source: pair.flash_source,
            expected_buy_out,
            expected_sell_out,
        })
    }

    /// Find optimal flash input for a 3-hop arb.
    pub fn find_optimal_size_3hop(
        &self,
        route:     &ThreeHopRoute,
        a_in:      U256, a_out: U256,
        b_in:      U256, b_out: U256,
        c_in:      U256, c_out: U256,
        max_input: U256,
    ) -> Option<SizeResult> {
        if a_in.is_zero() || b_in.is_zero() || c_in.is_zero() { return None; }

        let flash_fee = route.flash_source.fee_bps();
        let a_fee     = route.pool_a.fee_bps;
        let b_fee     = route.pool_b.fee_bps;
        let c_fee     = route.pool_c.fee_bps;

        let probe = max_input / U256::from(100u64);
        if three_hop_profit(
            probe,
            a_in, a_out, a_fee,
            b_in, b_out, b_fee,
            c_in, c_out, c_fee,
            flash_fee, self.gas_cost_wei,
        ) <= 0 { return None; }

        let mut lo = U256::from(1u64);
        let mut hi = max_input;
        for _ in 0..24 {
            if hi <= lo + U256::from(1u64) { break; }
            let mid = lo + (hi - lo) / U256::from(2u64);
            let p_mid = three_hop_profit(
                mid,
                a_in, a_out, a_fee,
                b_in, b_out, b_fee,
                c_in, c_out, c_fee,
                flash_fee, self.gas_cost_wei,
            );
            let p_next = three_hop_profit(
                mid + U256::from(1u64),
                a_in, a_out, a_fee,
                b_in, b_out, b_fee,
                c_in, c_out, c_fee,
                flash_fee, self.gas_cost_wei,
            );
            if p_next > p_mid { lo = mid; } else { hi = mid; }
        }

        let optimal = lo;
        let profit = three_hop_profit(
            optimal,
            a_in, a_out, a_fee,
            b_in, b_out, b_fee,
            c_in, c_out, c_fee,
            flash_fee, self.gas_cost_wei,
        );
        if profit <= 0 { return None; }
        let estimated_profit = U256::from(profit as u128);
        if estimated_profit < self.min_profit_wei { return None; }
        // For 3-hop, expected_buy_out is the output of hop A (the "buy" entry leg)
        let expected_buy_out  = amm_output(a_in, a_out, optimal, a_fee);
        let expected_sell_out = expected_buy_out + estimated_profit; // conservative approximation
        Some(SizeResult {
            optimal_input: optimal,
            estimated_profit,
            flash_source: route.flash_source,
            expected_buy_out,
            expected_sell_out,
        })
    }

    /// Dynamic minimum profit: base + boost for high-spread windows.
    pub fn dynamic_min_profit(&self, spread_bps: u64) -> U256 {
        let base  = self.min_profit_wei;
        let boost = U256::from(spread_bps.saturating_sub(65)) * base / U256::from(200u64);
        base + boost
    }
}

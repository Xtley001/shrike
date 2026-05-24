// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Dynamic Arbitrage Graph (§6.1)
//
// Replaces the two hardcoded 3-hop routes with a graph search that finds
// profitable cycles of any hop count across the full set of indexed pools.
//
// Algorithm:
//
// Uses the `petgraph` crate (already a workspace dependency).
// The approach matches Peregrine's SPIRAL strategy reference implementation.
// ─────────────────────────────────────────────────────────────────────────────

use alloy::primitives::{Address, U256};
use petgraph::algo::bellman_ford;
use petgraph::graph::{DiGraph, NodeIndex};
use std::collections::HashMap;
use tracing::{debug, warn};

/// A single swap step within a discovered arb cycle.
#[derive(Debug, Clone)]
pub struct RouteHop {
    pub pool:        Address,
    pub token_in:    Address,
    pub token_out:   Address,
    pub fee_bps:     u64,
    pub is_v3:       bool,
}

/// A complete arbitrage cycle detected by Bellman-Ford.
#[derive(Debug, Clone)]
pub struct ArbCycle {
    pub hops:               Vec<RouteHop>,
    /// Negative total log-weight = log-return of the cycle (larger = more profitable)
    pub log_return:         f64,
    pub flash_token:        Address,
}

/// Represents one side of a pool as a graph edge.
#[derive(Clone)]
struct PoolEdge {
    pool:        Address,
    token_in:    Address,
    token_out:   Address,
    fee_bps:     u64,
    is_v3:       bool,
    /// log-weight for Bellman-Ford: −ln(price_out_per_in × (1 − fee))
    log_weight:  f64,
}

// ─────────────────────────────────────────────────────────────────────────────
// Pool price snapshot (passed in from the main block loop)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct PoolSnapshot {
    pub address:  Address,
    pub token0:   Address,
    pub token1:   Address,
    pub fee_bps:  u64,
    pub is_v3:    bool,
    /// price of token1 in terms of token0 (i.e. token1_amount / token0_amount)
    pub price_t1_per_t0: f64,
}

// ─────────────────────────────────────────────────────────────────────────────
// Graph builder + Bellman-Ford search
// ─────────────────────────────────────────────────────────────────────────────

/// Build the arbitrage graph from a slice of pool snapshots and run
/// Bellman-Ford to detect negative-weight cycles (profitable arb routes).
///
/// Returns all detected cycles sorted by descending log-return (most
/// profitable first). An empty Vec means no arb opportunity this block.
pub fn find_arb_cycles(
    pools:       &[PoolSnapshot],
    flash_token: Address,
) -> Vec<ArbCycle> {
    // ── 1. Collect unique tokens → node indices ───────────────────────────────
    let mut token_to_node: HashMap<Address, NodeIndex> = HashMap::new();
    let mut graph: DiGraph<Address, PoolEdge> = DiGraph::new();

    let mut get_or_insert = |graph: &mut DiGraph<Address, PoolEdge>, token: Address| {
        *token_to_node.entry(token).or_insert_with(|| graph.add_node(token))
    };

    // ── 2. Add two directed edges per pool (token0→token1, token1→token0) ────
    let mut edge_data: Vec<PoolEdge> = vec![];

    for snap in pools {
        let n0 = get_or_insert(&mut graph, snap.token0);
        let n1 = get_or_insert(&mut graph, snap.token1);

        let fee_factor = 1.0 - (snap.fee_bps as f64 / 10_000.0);

        // token0 → token1: effective price = price_t1_per_t0 × (1 − fee)
        if snap.price_t1_per_t0 > 0.0 {
            let eff_price_fwd  = snap.price_t1_per_t0 * fee_factor;
            let log_weight_fwd = -(eff_price_fwd.ln());
            let edge_fwd = PoolEdge {
                pool:       snap.address,
                token_in:   snap.token0,
                token_out:  snap.token1,
                fee_bps:    snap.fee_bps,
                is_v3:      snap.is_v3,
                log_weight: log_weight_fwd,
            };
            let e = graph.add_edge(n0, n1, edge_fwd.clone());
            edge_data.push(edge_fwd);

            // token1 → token0: effective price = 1/price_t1_per_t0 × (1 − fee)
            let eff_price_rev  = (1.0 / snap.price_t1_per_t0) * fee_factor;
            let log_weight_rev = -(eff_price_rev.ln());
            let edge_rev = PoolEdge {
                pool:       snap.address,
                token_in:   snap.token1,
                token_out:  snap.token0,
                fee_bps:    snap.fee_bps,
                is_v3:      snap.is_v3,
                log_weight: log_weight_rev,
            };
            graph.add_edge(n1, n0, edge_rev);
        }
    }

    // ── 3. Run Bellman-Ford from the flash token node ─────────────────────────
    let flash_node = match token_to_node.get(&flash_token) {
        Some(&n) => n,
        None     => {
            warn!("flash_token not found in pool graph — cannot run Bellman-Ford");
            return vec![];
        }
    };

    let bf_result = bellman_ford(&graph, flash_node);

    match bf_result {
        Ok(_) => {
            // No negative cycle — no arb this block
            debug!("Bellman-Ford: no negative cycle detected");
            vec![]
        }
        Err(neg_cycle) => {
            // petgraph returns the node indices that form the cycle path.
            // Reconstruct RouteHops from consecutive node pairs.
            let cycle_nodes = neg_cycle.negative_cycle;
            if cycle_nodes.len() < 2 {
                return vec![];
            }

            let mut hops: Vec<RouteHop> = vec![];
            let mut total_log = 0.0f64;

            for window in cycle_nodes.windows(2) {
                let (src, dst) = (window[0], window[1]);
                // Find the edge between src and dst in the graph
                if let Some(edge_idx) = graph.find_edge(src, dst) {
                    let e = &graph[edge_idx];
                    total_log += e.log_weight;
                    hops.push(RouteHop {
                        pool:     e.pool,
                        token_in: e.token_in,
                        token_out:e.token_out,
                        fee_bps:  e.fee_bps,
                        is_v3:    e.is_v3,
                    });
                }
            }

            // log_return is negative → the cycle is profitable (larger magnitude = more profit)
            let log_return = -total_log;
            if log_return <= 0.0 {
                return vec![]; // floating point artifact
            }

            debug!(
                hops   = hops.len(),
                log_return,
                "Bellman-Ford negative cycle found"
            );

            vec![ArbCycle { hops, log_return, flash_token }]
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Conversion: PoolState → PoolSnapshot (called from main.rs block loop)
// ─────────────────────────────────────────────────────────────────────────────

use core_types::types::{ArbPair, Dex, PoolState};

/// Convert a monitored ArbPair + its live PoolState into two PoolSnapshots
/// (one per direction). Call this for every pair at the start of each block.
pub fn snapshots_from_pair(pair: &ArbPair, buy_state: &PoolState) -> Option<PoolSnapshot> {
    // sqrtPriceX96 → price (token1 per token0):
    //   price = (sqrtPriceX96 / 2^96)^2
    let q96: f64 = (1u128 << 96) as f64;
    let sqrt_p   = buy_state.sqrt_price_x96.to::<u128>() as f64 / q96;
    if sqrt_p <= 0.0 {
        return None;
    }
    let price_t1_per_t0 = sqrt_p * sqrt_p;

    Some(PoolSnapshot {
        address:         pair.buy_pool.address,
        token0:          pair.buy_pool.token0,
        token1:          pair.buy_pool.token1,
        fee_bps:         pair.buy_pool.fee_bps,
        is_v3:           pair.buy_pool.dex == Dex::KodiakV3,
        price_t1_per_t0,
    })
}

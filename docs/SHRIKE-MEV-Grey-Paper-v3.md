# SHRIKE: BERA-MEV Technical Grey Paper v3.1
### Cross-DEX Arbitrage and MEV Extraction on Berachain Mainnet

**Classification:** Operational Build Reference  
**Chain:** Berachain Mainnet — EVM-compatible, CometBFT consensus  
**Scope:** Flash-swap arbitrage, tick-aware sizing, MEV supply chain, latency engineering, capital architecture, dashboard PWA  
**Revised:** May 2026 — v2.3  
**Status:** Active — deployment-ready specification  
**System Name:** Shrike

---

## Table of Contents

1. [Berachain System Properties](#1-berachain-system-properties)
2. [DEX Taxonomy](#2-dex-taxonomy)
3. [Arbitrage Opportunity Surfaces](#3-arbitrage-opportunity-surfaces)
4. [Flash Capital Architecture](#4-flash-capital-architecture)
5. [Optimal Sizing — Tick-Aware Binary Search](#5-optimal-sizing--tick-aware-binary-search)
6. [Profitability Model](#6-profitability-model)
7. [Monitoring Matrix — Active Pairs](#7-monitoring-matrix--active-pairs)
8. [Full Execution Flow](#8-full-execution-flow)
9. [Smart Contract Specification](#9-smart-contract-specification)
10. [Node Infrastructure Layer](#10-node-infrastructure-layer)
11. [MEV Supply Chain Positioning](#11-mev-supply-chain-positioning)
12. [Simulation Stack](#12-simulation-stack)
13. [Latency Architecture](#13-latency-architecture)
14. [Capital Architecture](#14-capital-architecture)
15. [Risk Register](#15-risk-register)
16. [Dependency Manifest](#16-dependency-manifest)
17. [Build Phases](#17-build-phases)
18. [Compounding Flywheel](#18-compounding-flywheel)
19. [Quick Reference](#19-quick-reference)
20. [Shrike Dashboard — Frontend Engineering](#20-shrike-dashboard--frontend-engineering)

---

## 1. Berachain System Properties

### 1.1 Chain Parameters

| Property | Value | MEV Implication |
|----------|-------|-----------------|
| Block time | 4–6 seconds (CometBFT) | Builder deadline set to +12 s to account for variance |
| Consensus | Proof-of-Liquidity (PoL) | BGT emission creates native token volatility and LST arb surfaces |
| EVM compatibility | Full | All Ethereum Solidity/ABI patterns work identically |
| Gas cost | ~$0.001–$0.01/tx | Failed transactions are negligible; simulate aggressively |
| Native token | BERA | Volatile relative to HONEY; creates persistent AMM mispricings |
| Stablecoin | HONEY (protocol-native) | Core of flash capital stack; ~$100M total on-chain supply |
| Block building | CometBFT-derived consensus | No MEV-Boost; no `eth_sendBundle`; speed over routing wins |

### 1.2 PoL Mechanism and Arb Implications

Berachain's Proof-of-Liquidity requires validators to direct BGT emissions toward whitelisted liquidity pools. The MEV implication is that BGT emission events create predictable and recurring price dislocations:

- BGT unlock events → BERA sell pressure → Kodiak AMMs lag in repricing vs WOOFi oracles
- iBGT/BGT peg tension → liquid staking token premium/discount arb windows
- stBERA/BERA ratio drift → LST arbitrage surface unique to Berachain

These are structural, recurring opportunity sources. Operators who monitor BGT emission schedules and track the BGT→iBGT conversion queue health hold an information edge that pure price-feed bots do not.

### 1.3 What Is Not Available

The November 2025 BEX exploit resulted in the permanent disabling of BEX flash loans. The full flash capital stack in this document is built exclusively on Kodiak V3. BEX flash loans will not return.

---

## 2. DEX Taxonomy

| Protocol | AMM Type | Price Discovery | Arb Surface |
|----------|----------|-----------------|-------------|
| Kodiak V3 | Concentrated liquidity (UniV3 fork) | Tick-based; lags on large rebalances | Primary flash source AND arb target |
| Kodiak V2 | Full-range constant product (x·y=k) | Classic AMM; slower to reprice than V3 | vs V3 divergence — highest frequency arb |
| WOOFi | Synthetic AMM + Chainlink oracle | Oracle-fed; lags during high volatility | Oracle lag vs AMM — widest spreads |
| BrownFi | Standard AMM | On-chain | Thinner books = wider spread, smaller size |
| BEX | Weighted pool AMM (Balancer V2 fork) | Portfolio-weighted | Flash loans disabled; arb possible without flash capital |
| Ooga Booga | Aggregator / router | Routes across above | Not a pool; cannot arb directly |

---

## 3. Arbitrage Opportunity Surfaces

### Surface 1 — Kodiak V2 vs Kodiak V3 (Highest Frequency)

V2 is full-range constant product; V3 is concentrated liquidity with tick-based repricing. When a large trade moves price on V2, V3 ticks do not reprice instantly. The divergence window is 1–3 blocks (2–6 seconds). Spread is typically narrow (0.5–1.0%) but occurs frequently. This is the baseline arb surface — always monitored, always running.

### Surface 2 — Kodiak V3 vs WOOFi (Widest Spreads)

WOOFi uses Chainlink oracle-based synthetic pricing. Chainlink price updates propagate with a delay — typically 200–800ms from the oracle `transmit()` transaction to block inclusion. During this window and for 1–3 subsequent blocks, WOOFi's on-chain price diverges from Kodiak V3. During high-volatility macro events, these windows are wider (1–3%) and predictable. This is the highest-margin arb surface on Berachain.

The WOOFi-specific oracle update fires through the WooPP `_updateState()` function, triggering a `WooOracleUpdated` event. Monitoring the pending mempool for this call gives 200–800ms of advance notice before on-chain price moves.

### Surface 3 — Kodiak V3 vs BrownFi (Small Size, High Alpha)

BrownFi's thinner liquidity means slower price correction. Spreads are wider than V2/V3 but sizing is constrained by available depth. This surface is less competed precisely because sizing constraints limit extractable value per trade.

---

## 4. Flash Capital Architecture

### 4.1 Architectural Separation

```
FLASH SOURCE POOLS ──► WHERE YOU BORROW CAPITAL
  3 deep Kodiak V3 pools. Selected by cheapest fee that fits trade size.

MONITORING PAIRS ──► WHAT YOU WATCH FOR PRICE DIVERGENCE
  10+ pairs across multiple DEXs.
  Any spread hit triggers a trade funded by the cheapest flash source.
```

These two layers are fully independent. A spread opportunity on BERA/HONEY is funded by borrowing from the HONEY/USDC flash pool. The flash pool is your capital source. The arb pair is where you extract profit. They are never conflated.

### 4.2 Flash Source 1 — HONEY/USDC (0.05%) — Default

| Parameter | Value |
|-----------|-------|
| Fee tier | 0.05% |
| Fee on $5M borrow | $2,500 |
| One-sided depth | Queried live via `slot0()` + `liquidity()` each block |
| Max practical flash | Determined by live depth query, not static estimate |
| Capital borrowed | HONEY |
| Token volatility risk | Zero — both stablecoins |
| Break-even spread | 0.55% |
| Trigger threshold | ≥ 0.65% |

Default and first-choice for every trade. The 0.05% cost is 6× cheaper than the 0.30% tier. On $5M, that is a $12,500 fee saving per execution. Route here unless live depth is insufficient for the required size.

### 4.3 Flash Source 2 — HONEY/WETH (0.30%) — ETH Pair Fallback

| Parameter | Value |
|-----------|-------|
| Fee tier | 0.30% |
| Fee on $5M borrow | $15,000 |
| One-sided depth | Queried live each block |
| Capital borrowed | WETH or HONEY |
| Token volatility risk | Medium — WETH moves intra-block |
| Break-even spread | 0.80% |
| Trigger threshold | ≥ 0.90% |

Used when HONEY/USDC pool has insufficient live depth, or when the arb pair is WETH-denominated and borrowing WETH directly eliminates a mid-trade conversion step.

### 4.4 Flash Source 3 — WBTC/HONEY (0.30%) — BTC Arbs Only

| Parameter | Value |
|-----------|-------|
| Fee tier | 0.30% |
| Fee on $3M borrow | $9,000 |
| One-sided depth | Queried live each block |
| Capital borrowed | WBTC or HONEY |
| Token volatility risk | High — BTC moves fast globally |
| Break-even spread | 0.85% |
| Trigger threshold | ≥ 1.00% |

Used exclusively for WBTC-denominated arb. Hard cap flash size at $2M unless live depth query confirms sufficient headroom.

### 4.5 Live Pool Depth Query

All hardcoded depth estimates are replaced with live queries executed before every trade sizing calculation.

```rust
use alloy::primitives::{Address, U256};

async fn live_one_sided_depth(
    provider: &impl Provider,
    pool: Address,
    token_in: Address,
) -> eyre::Result<U256> {
    let slot0 = kodiak_v3_pool::slot0(provider, pool).await?;
    let sqrt_price = slot0.sqrtPriceX96;
    let active_liquidity = kodiak_v3_pool::liquidity(provider, pool).await?;
    let depth = compute_one_sided_depth(active_liquidity, sqrt_price, token_in == slot0.token0)?;
    Ok(depth)
}
```

This function is called once per detected opportunity before the binary search sizing step. The result becomes the `hi` bound in the binary search.

### 4.6 Dynamic Flash Source Routing

```rust
async fn select_flash_source(
    spread_bps: u64,
    required_size: U256,
    arb_pair: TokenPair,
    provider: &impl Provider,
) -> Option<FlashSource> {
    if spread_bps >= 65 {
        let depth = live_one_sided_depth(provider, HONEY_USDC_POOL, HONEY).await.ok()?;
        if depth >= required_size {
            return Some(FlashSource::HoneyUsdc);
        }
    }
    if spread_bps >= 90 {
        let depth = live_one_sided_depth(provider, HONEY_WETH_POOL, HONEY).await.ok()?;
        if depth >= required_size {
            return Some(FlashSource::HoneyWeth);
        }
    }
    if arb_pair.involves(WBTC) && spread_bps >= 100 {
        let depth = live_one_sided_depth(provider, WBTC_HONEY_POOL, HONEY).await.ok()?;
        if depth >= required_size {
            return Some(FlashSource::WbtcHoney);
        }
    }
    None
}
```

---

## 5. Optimal Sizing

### 5.1 Why the Constant-Product Formula Is Wrong for V3

The formula `optimal_in = sqrt(r0_a × r0_b × Price_b / Price_a) − r0_a` is derived from `x * y = k` (Uniswap V2 constant-product mechanics). Kodiak V3 is tick-based concentrated liquidity. Only liquidity within the current active tick range participates. When a large swap crosses a tick boundary, effective liquidity changes mid-execution. The sqrt formula oversizes the trade, causing slippage to exceed the modelled spread or the transaction to revert.

### 5.2 Complete Profit Function

```
profit(x) = (sell_price(x) - buy_price(x)) × x
           - (flash_fee_bps / 10000) × x
           - (buy_pool_fee_bps / 10000) × x
           - (sell_pool_fee_bps / 10000) × x
           - slippage(x)
           - gas_cost

Constraint: x ≤ live_one_sided_depth(flash_pool)
Objective:  find x that maximises profit(x)
```

The flash fee is subtracted from the profit function **before** the binary search optimises input size. At $5M with the 0.30% flash pool, the fee is $15,000. Ignoring this shifts the optimum upward into unprofitable territory near break-even spreads.

### 5.3 Binary Search Implementation

```rust
fn optimal_v3_input(
    pool: KodiakV3Pool,
    sell_pool: Pool,
    flash_source: FlashSource,
    min_profit: U256,
    live_depth: U256,
) -> Option<U256> {
    let flash_fee_bps = flash_source.fee_bps();
    let mut lo = U256::from(1_000);
    let mut hi = live_depth;

    while hi - lo > U256::from(100) {
        let mid = (lo + hi) / U256::from(2);
        let profit = simulate_arb_profit(mid, &pool, &sell_pool, flash_fee_bps);
        if profit > min_profit {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    let final_profit = simulate_arb_profit(lo, &pool, &sell_pool, flash_fee_bps);
    if final_profit > min_profit { Some(lo) } else { None }
}
```

### 5.4 simulate_arb_profit Detail

```rust
fn simulate_arb_profit(
    input: U256,
    buy_pool: &KodiakV3Pool,
    sell_pool: &Pool,
    flash_fee_bps: u64,
) -> U256 {
    let buy_output   = quoter_quote_exact_input_single(buy_pool, input);
    let sell_proceeds = quote_sell(sell_pool, buy_output);
    let flash_fee    = input * U256::from(flash_fee_bps) / U256::from(10_000);
    let buy_fee      = input * U256::from(buy_pool.fee_bps) / U256::from(10_000);
    let sell_fee     = sell_proceeds * U256::from(sell_pool.fee_bps) / U256::from(10_000);
    let gas_cost     = U256::from(GAS_COST_HONEY);

    if sell_proceeds > input + flash_fee + buy_fee + sell_fee + gas_cost {
        sell_proceeds - input - flash_fee - buy_fee - sell_fee - gas_cost
    } else {
        U256::ZERO
    }
}
```

---


### WooFi PMM Sizing

WooFi uses a Proactive Market Maker with an off-chain oracle. Output is approximately linear for arb-sized inputs — there is no x·y=k curvature. The binary search is not applicable. For WooFi sell-leg pairs the optimizer uses `woofi_linear_output` (oracle price from `sqrtPriceX96`) and returns the flash capital cap directly as the optimal size. This eliminates systematic under-sizing on the three Tier 1 pairs.

## 6. Profitability Model

### 6.1 Unit Economics — Standard $5M Trade (HONEY/USDC Flash Source)

| Component | Calculation | Value |
|-----------|-------------|-------|
| Gross spread (0.8%) | 0.008 × $5,000,000 | +$40,000 |
| Flash swap fee (0.05%) | 0.0005 × $5,000,000 | −$2,500 |
| Buy-side fee — Kodiak V2 (0.3%) | 0.003 × $5,000,000 | −$15,000 |
| Sell-side fee — WOOFi (0.1%) | 0.001 × $5,000,000 | −$5,000 |
| Slippage (tick-aware, 0.1% conservative) | 0.001 × $5,000,000 | −$5,000 |
| Gas cost | Fixed | −$0.01 |
| **Net Profit** | | **+$12,500** |

### 6.2 Break-Even Spread by Flash Source

| Flash Pool | Flash Fee | Buy Fee | Sell Fee | Slippage | Total Cost | Min Spread |
|------------|-----------|---------|----------|----------|------------|------------|
| HONEY/USDC (0.05%) | 0.05% | 0.30% | 0.10% | 0.10% | 0.55% | 0.55% |
| HONEY/WETH (0.30%) | 0.30% | 0.30% | 0.10% | 0.10% | 0.80% | 0.80% |
| WBTC/HONEY (0.30%) | 0.30% | 0.30% | 0.10% | 0.15% | 0.85% | 0.85% |

Trigger threshold is set 0.10% above break-even to maintain a ~$5,000 buffer per $5M trade.

### 6.3 Spread Sensitivity (per $5M, HONEY/USDC flash source)

| Available Spread | Net Profit | Status |
|-----------------|------------|--------|
| 1.50% | +$47,500 | ✅ Excellent |
| 0.80% | +$12,500 | ✅ Profitable |
| 0.60% | +$2,500 | ⚠️ Marginal |
| 0.55% | $0 | 🚫 Break-even |
| 0.40% | −$7,500 | ❌ Losing |

Every 0.10% spread on $5M = $5,000 net.

### 6.4 Realistic P&L Scenarios

| Daily Frequency | Avg Net/Trade | Daily P&L | Monthly | Annual |
|----------------|---------------|-----------|---------|--------|
| 2 trades/day | $5,000 | $10,000 | $300,000 | $3,600,000 |
| 5 trades/day | $3,000 | $15,000 | $450,000 | $5,400,000 |
| 10 trades/day | $1,500 | $15,000 | $450,000 | $5,400,000 |

Figures are illustrative. Validate all assumptions against live spread distribution data before scaling. Collect at minimum 2 weeks of live spread data (Phase 1) before committing significant capital.

### 6.5 Flash Size Ceiling

| Constraint | Detail |
|-----------|--------|
| Total HONEY supply on-chain | ~$100M (hard ceiling) |
| Max single Kodiak V3 pool (one-sided) | Queried live — fluctuates; ~$5–15M historically |
| WETH + WBTC total across all pools | ~$5–20M |
| Practical max per trade | ~$5–10M |

Above $10M, round-trip slippage across tick boundaries destroys the spread. Flash ceiling is set by live pool depth, not ambition.

---

## 7. Monitoring Matrix — Active Pairs

Five pairs are active at launch. All sell legs are confirmed structurally valid. WooFi sell legs use oracle-based linear pricing in the optimizer (not constant-product).

### Tier 1 — Core WooFi Arb (Oracle Lag vs AMM)

| # | Pair | Buy DEX | Sell DEX | Flash Source | Min Spread | Frequency | Alpha |
|---|------|---------|----------|--------------|------------|-----------|-------|
| 1 | HONEY/USDC | KodiakV3 5 bps | WooFi | HONEY/USDC 5 bps | 65 bps | High | Medium |
| 2 | HONEY/WETH | KodiakV3 30 bps | WooFi | HONEY/WETH 30 bps | 90 bps | High | Medium |
| 3 | WBTC/HONEY | KodiakV3 30 bps | WooFi | WBTC/HONEY 30 bps | 100 bps | Medium | Medium |

### Tier 2 — Native Token / Ecosystem

| # | Pair | Buy DEX | Sell DEX | Flash Source | Min Spread | Frequency | Alpha |
|---|------|---------|----------|--------------|------------|-----------|-------|
| 4 | BERA/HONEY | KodiakV3 30 bps | BEX | HONEY/USDC 5 bps | 75 bps | Medium | High |
| 5 | iBGT/HONEY | KodiakV3 30 bps | BrownFi | HONEY/USDC 5 bps | 85 bps | Low | High |

### 3-Hop Routes

| Route | Pools | Flash Source |
|-------|-------|-------------|
| HONEY → USDC → WETH → HONEY | KodiakV3 / KodiakV3 / BrownFi | HONEY/USDC |
| HONEY → BERA → USDC → HONEY | KodiakV3 / KodiakV2 / WooFi | HONEY/USDC |

**iBGT/HONEY:** Monitor BGT emission schedule. Emission events drive iBGT/HONEY divergence before market correction.

**Expansion:** Additional pairs (stBERA/BERA, WBTC/USDC, WETH/USDC) may be reintroduced if token paths and sell pool interfaces are confirmed structurally valid for the target DEX.

---

## 8. Full Execution Flow

Every step occurs atomically within a single block. Either all succeed and you profit, or the transaction reverts and you pay gas only (~$0.001–$0.01). Builder deadline is set to +12 s to accommodate CometBFT block time variance.

```
T = 0ms   Bot detects: TOKEN_X = $1.000 on Kodiak V2
                       TOKEN_X = $1.008 on WOOFi
          Spread: 0.8% — exceeds 0.65% threshold.

          Live depth query: HONEY/USDC pool → $12M one-sided. Sufficient.
          Binary search: optimal input = $5.1M (tick-aware, all fees included).
          Flash source selected: HONEY/USDC (0.05%).

          revm simulation: confirms $12,500 net profit at this size.
          Pre-signed tx already built (spread was at 0.70% one cycle ago).
          Transaction fired via eth_sendRawTransaction to local node.

T = 1ms   Contract calls Kodiak V3 HONEY/USDC pool (0.05%):
          "Flash swap $5,100,000 HONEY."
          Pool sends $5,100,000 HONEY to contract.
          Owed back: $5,100,000 × 1.0005 = $5,102,550 HONEY.

T = 2ms   Contract uses $5,100,000 HONEY to buy TOKEN_X on Kodiak V2.
          Kodiak V2 trading fee: 0.30%.
          Quoter-confirmed output: ~5,084,700 TOKEN_X.

T = 3ms   Contract sells 5,084,700 TOKEN_X on WOOFi at $1.008.
          WOOFi sell fee: 0.10%.
          Proceeds: ~$5,121,500 HONEY.

T = 4ms   On-chain profit check: $5,121,500 − $5,102,550 = $18,950.
          require(actualProfit >= MIN_PROFIT) passes.
          Contract repays $5,102,550 HONEY to Kodiak V3 pool.
          Remaining $18,950 HONEY swept to profit wallet.

T = 5ms   Block confirms. Gas: ~$0.01.
          Net profit: ~$18,950 HONEY.

REVERT PATH:
  If T=3 fails (price moved, slippage exceeded, profit check fails):
    Entire transaction reverts atomically.
    Kodiak V3 pool: loses nothing.
    Operator: pays gas only — ~$0.01.
```

---

## 9. Smart Contract Specification

### 9.1 Flash Callback Interface

```solidity
// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

interface IKodiakV3FlashCallback {
    function uniswapV3FlashCallback(
        uint256 fee0,
        uint256 fee1,
        bytes calldata data
    ) external;
}
```

Kodiak V3 is a direct UniV3 fork. The callback name is `uniswapV3FlashCallback` — verbatim. Verify the ABI against the deployed Kodiak V3 contract before mainnet deployment.

### 9.2 Multi-Pool Whitelist Callback Validation

```solidity
mapping(address => bool) public approvedFlashPools;

constructor(address[] memory _pools) {
    for (uint256 i = 0; i < _pools.length; i++) {
        approvedFlashPools[_pools[i]] = true;
    }
}

function uniswapV3FlashCallback(
    uint256 fee0,
    uint256 fee1,
    bytes calldata data
) external override {
    assembly {
        mstore(0x00, caller())
        mstore(0x20, approvedFlashPools.slot)
        let isApproved := sload(keccak256(0x00, 0x40))
        if iszero(isApproved) {
            revert(0, 0)
        }
    }
    _executeArb(fee0, fee1, data);
}
```

### 9.3 Token0-Only Borrow Enforcement

The contract only supports token0 borrows. `repayAmt = borrowed + fee0`. If `amount1` were nonzero, `fee1` would be silently ignored and the flash pool under-repaid. This is enforced at execute time:

```solidity
// In executeArb / executeArb3Hop
if (p.amount1 != 0) revert InvalidAmounts();
```

### 9.4 MaxRepayAmount Guard

```solidity
uint256 internal _expectedRepay0;

function uniswapV3FlashCallback(
    uint256 fee0,
    uint256 fee1,
    bytes calldata data
) external override {
    // fee1 is always zero — amount1 == 0 is enforced at call site
    (uint256 amount0,) = abi.decode(data, (uint256, uint256));
    require(amount0 + fee0 <= _expectedRepay0 * 1001 / 1000, "RepayExceeded0");
    _executeArb(fee0, data);
}
```

### 9.5 On-Chain Profit Floor Guard

```solidity
uint256 public constant MIN_PROFIT = [OPERATOR_DEFINED];

error InsufficientProfit(uint256 got, uint256 needed);

function _executeArb(uint256 fee0, uint256 fee1, bytes calldata data) internal {
    uint256 balanceBefore = HONEY.balanceOf(address(this));
    // --- buy and sell logic ---
    uint256 balanceAfter = HONEY.balanceOf(address(this));
    uint256 repayAmount = amount + fee0;

    if (balanceAfter < repayAmount + MIN_PROFIT) {
        revert InsufficientProfit(
            balanceAfter > repayAmount ? balanceAfter - repayAmount : 0,
            MIN_PROFIT
        );
    }

    // Return-value check — _safeTransfer wrapper in live contract
    bool ok0 = HONEY.transfer(msg.sender, repayAmount);
    require(ok0, "transfer failed");
    uint256 profit = balanceAfter - repayAmount;
    bool ok1 = HONEY.transfer(PROFIT_WALLET, profit);
    require(ok1, "transfer failed");
}
```

### 9.6 Emergency Pause

```solidity
bool public paused;
address public immutable owner;

error ContractPaused();

modifier notPaused() {
    if (paused) revert ContractPaused();
    _;
}

function emergencyPause() external onlyOwner { paused = true; }
function unpause() external onlyOwner { paused = false; }
```

`emergencyPause` is callable by the owner only and immediately stops all flash callbacks. Call it the moment any anomalous on-chain behaviour is detected.

### 9.7 Yul Hot Paths

**Caller validation (~2,400 gas saved vs Solidity `require`):**
```solidity
assembly {
    if iszero(eq(caller(), APPROVED_POOL)) {
        revert(0, 0)
    }
}
```

**Token transfer (~300 gas saved per transfer):**
```solidity
assembly {
    mstore(0x00, 0xa9059cbb00000000000000000000000000000000000000000000000000000000)
    mstore(0x04, and(to, 0xffffffffffffffffffffffffffffffffffffffff))
    mstore(0x24, amount)
    if iszero(call(gas(), token, 0, 0x00, 0x44, 0x00, 0x20)) {
        revert(0, 0)
    }
}
```

### 9.7 Access List Transactions (EIP-2930)

Cold storage slot reads cost 2,100 gas. Warm reads cost 100 gas. Pre-warming via access list converts all cold reads for the transaction's lifecycle. For a typical arb touching 10–20 storage slots, this saves ~20,000 gas per transaction.

```rust
let access_list = vec![
    AccessListItem {
        address: HONEY_USDC_POOL,
        storage_keys: vec![SLOT0_SLOT, LIQUIDITY_SLOT, FEE_SLOT],
    },
    AccessListItem {
        address: ARB_CONTRACT,
        storage_keys: vec![APPROVED_POOLS_SLOT, PAUSED_SLOT, MIN_PROFIT_SLOT],
    },
    AccessListItem {
        address: HONEY_TOKEN,
        storage_keys: vec![BALANCE_SLOT_CONTRACT, ALLOWANCE_SLOT],
    },
];
```

### 9.8 Storage Minimisation

- All pool, token, and wallet addresses declared `immutable` — zero read cost
- `MIN_PROFIT` declared `constant` — embedded in bytecode
- Every parameter passable as calldata stays as calldata — never stored
- No state written inside the callback except `_expectedRepay` values

### 9.9 Custom Errors Over String Reverts

```solidity
error InsufficientProfit(uint256 got, uint256 needed);
error RepayExceeded(uint256 actual, uint256 max);
error ContractPaused();
error UnauthorizedCaller(address caller);
```

All revert paths use custom errors. String reverts (~2,000+ gas) are not used anywhere.

---

## 10. Node Infrastructure Layer

### 10.1 Self-Hosted Full Node

Public RPC endpoints introduce 50–300ms of latency. Run a self-hosted full node using the official Berachain client. For Ethereum-side infrastructure: run Reth — Rust-native, IPC socket latency in microseconds.

### 10.2 Connection Priority

| Connection Type | Round-trip Latency | Condition |
|----------------|--------------------|-----------|
| IPC (local socket) | ~0.1ms | Bot and node on same machine |
| WebSocket | ~1–5ms | Bot and node co-located on local network |
| HTTP | ~5–50ms minimum | Never — not used for block subscription |

```rust
// IPC — primary connection
let provider = ProviderBuilder::new()
    .on_ipc("/var/run/berachain/bera.ipc")
    .await?;

// WebSocket — fallback
let provider = ProviderBuilder::new()
    .on_ws(WsConnect::new("ws://127.0.0.1:8546"))
    .await?;
```

### 10.3 Mempool Access

The local node's mempool is a private intelligence feed. Pending transactions are visible before block inclusion. This is the foundation of oracle frontrunning — the Chainlink `transmit()` call is visible in the local mempool 200–800ms before block inclusion.

```rust
let full_tx_stream = provider
    .subscribe_full_pending_transactions()
    .await?;
```

### 10.4 Geographic Co-location

Co-locate with the majority of Berachain validators. For Ethereum oracle monitoring: Equinix NY5 (Newark, NJ) dominates Ethereum mainnet validator geography. Co-location is mandatory when competing for positions above $1M per trade.

---

## 11. MEV Supply Chain Positioning

### 11.1 Berachain Block Building — CometBFT Architecture

- `eth_sendBundle` is **not supported** on Berachain. There is no MEV-Boost relay marketplace.
- Block building is first-come-first-served at the validator level.
- Transaction submission speed is the only lever. Latency optimisation replaces bundle strategy entirely on Berachain.

### 11.2 Berachain Transaction Submission

```rust
async fn submit_transaction(
    provider: &impl Provider,
    signed_tx: Bytes,
) -> eyre::Result<TxHash> {
    let hash = provider
        .send_raw_transaction(signed_tx)
        .await?;
    Ok(hash)
}
```

Submit once, to the local node, via IPC. No benefit to multiple endpoints on Berachain.

### 11.3 Ethereum Oracle Infrastructure (MEV-Share)

For Chainlink `transmit()` frontrunning on the Ethereum side:

```rust
async fn submit_to_eth_builders(bundle: BundleRequest) -> eyre::Result<()> {
    let builders = vec![
        "https://relay.flashbots.net",
        "https://rpc.titanbuilder.xyz",
        "https://rpc.beaverbuild.org",
        "https://rsync-builder.xyz",
        "https://builder0x69.io",
    ];
    let futures: Vec<_> = builders.iter()
        .map(|url| send_bundle_to(url, &bundle))
        .collect();
    futures::future::join_all(futures).await;
    Ok(())
}
```

---

## 12. Simulation Stack

### 12.1 Local EVM Simulation with revm

Never fire blind. `revm` runs inside the bot process with no network round trip — fork chain state, apply the transaction locally, get exact output in 1–10ms.

```rust
let db = CacheDB::new(EthersDB::new(
    Arc::clone(&provider),
    Some(BlockId::latest()),
));

let mut evm = Evm::builder()
    .with_db(db)
    .modify_tx_env(|tx| {
        tx.caller          = executor_address;
        tx.transact_to     = TransactTo::Call(arb_contract_address);
        tx.data            = calldata.into();
        tx.value           = U256::ZERO;
        tx.gas_limit       = 500_000;
    })
    .build();

let result = evm.transact()?;
```

### 12.2 Quoter Simulation Inside revm

```rust
fn quoter_quote_exact_input_single(
    pool: &KodiakV3Pool,
    amount_in: U256,
    evm: &mut Evm<'_, CacheDB<EthersDB>>,
) -> U256 {
    let calldata = encode_quote_exact_input_single(
        pool.token_in, pool.token_out, pool.fee, amount_in, U256::ZERO,
    );
    evm.modify_tx_env(|tx| {
        tx.transact_to = TransactTo::Call(KODIAK_V3_QUOTER);
        tx.data = calldata.into();
    });
    let result = evm.transact().unwrap();
    decode_quote_output(result.result.output().unwrap())
}
```

### 12.3 Gas Estimation

Simulate with `revm`, read exact gas from result, add 12% buffer:

```rust
let simulated_gas = result.result.gas_used();
let gas_limit = simulated_gas * 112 / 100;
```

---

## 13. Latency Architecture

### 13.1 Full Pipeline Timing

| Stage | Latency Range | Reduction Method |
|-------|--------------|-----------------|
| Block propagation to node | 10–50ms | Co-location, dedicated hardware |
| Parse block + update state | 1–3ms | `simd-json` + `rkyv` zero-copy deserialization |
| Opportunity detection | 0.1–1ms | In-memory computation, no RPC |
| Live depth query (slot0) | 0.1–0.5ms | revm, warm cache |
| Binary search sizing (revm) | 1–5ms | Warm cache, minimal state |
| Transaction encoding + signing | 0.1ms | Pre-signed tx used |
| Submission to local node (IPC) | 0.1ms | IPC socket |
| **Total** | **12–60ms** | **Target: under 50ms** |

### 13.2 Pre-Signing Pattern with maxTimestamp

```rust
impl WatchedPair {
    async fn update(&mut self, new_spread: f64, wallet: &PrivateKeySigner,
                    current_timestamp: u64, provider: &impl Provider) {
        if new_spread > 0.55 && self.pre_signed_tx.is_none() {
            let live_depth = live_one_sided_depth(provider, HONEY_USDC_POOL, HONEY)
                .await.unwrap_or(U256::ZERO);
            let optimal = optimal_v3_input(
                self.pair.buy_pool.clone(), self.pair.sell_pool.clone(),
                FlashSource::HoneyUsdc, MIN_PROFIT, live_depth,
            );
            if let Some(input_size) = optimal {
                let calldata = encode_arb_calldata(self.pair, input_size);
                let tx = TransactionRequest::default()
                    .to(ARB_CONTRACT)
                    .input(calldata)
                    .gas_limit(self.estimated_gas + self.estimated_gas / 8)
                    .max_timestamp(current_timestamp + 2);
                self.pre_signed_tx = Some(wallet.sign_transaction(tx).await.unwrap().into());
                self.pre_sign_timestamp = current_timestamp;
            }
        }
        if self.pre_signed_tx.is_some() && current_timestamp - self.pre_sign_timestamp > 4 {
            self.pre_signed_tx = None;
        }
        if new_spread >= 0.65 {
            if let Some(ref signed) = self.pre_signed_tx {
                submit_transaction(provider, signed.clone()).await.ok();
                self.pre_signed_tx = None;
            }
        }
        self.last_spread = new_spread;
    }
}
```

### 13.3 WOOFi Oracle Monitoring

```rust
let woofi_filter = Filter::new()
    .address(WOOFI_WOO_PP_ADDRESS)
    .event("WooOracleUpdated(address,uint128,uint128)");

let woofi_update_stream = provider.subscribe_logs(&woofi_filter).await?;

woofi_update_stream.for_each(|log| async {
    let (base_token, new_price, _) = decode_woo_oracle_updated(&log);
    let kodiak_price = get_kodiak_v3_price(base_token).await;
    let spread = compute_spread(new_price, kodiak_price);
    if spread >= WOOFI_TRIGGER_BPS {
        tokio::spawn(build_and_fire_woofi_arb(base_token, new_price, spread));
    }
}).await;
```

### 13.4 Async Everything

```rust
provider.subscribe_blocks().await?.for_each(|block| async {
    tokio::spawn(monitor_all_pairs(block.clone(), provider.clone()));
    tokio::spawn(update_oracle_prices(block.clone(), provider.clone()));
    tokio::spawn(check_new_pools(block.clone(), provider.clone()));
    tokio::spawn(update_pool_depths(block.clone(), provider.clone()));
}).await;
```

### 13.5 Concurrent Pool State Store

```rust
static POOL_STATE: Lazy<DashMap<Address, PoolState>> = Lazy::new(DashMap::new);

POOL_STATE.insert(pool_address, new_state);

if let Some(state) = POOL_STATE.get(&pool_address) {
    let spread = compute_spread(&state);
}
```

---

## 14. Capital Architecture

### 14.1 Wallet Separation

| Wallet | Purpose | Exposure |
|--------|---------|----------|
| Executor wallet | Holds gas only. Signs transactions. Interacts with contracts. | Exposed |
| Profit wallet | Receives swept profit. Never interacts with contracts directly. | Protected |
| Contract address | Never holds funds between blocks. Swept to profit wallet after every execution. | Minimal |

### 14.2 Gas Budget Management

```rust
struct GasBudget {
    daily_limit_gwei:   u64,
    spent_today_gwei:   AtomicU64,
    max_priority_fee:   u64,
}

impl GasBudget {
    fn can_fire(&self, estimated_gas_gwei: u64) -> bool {
        let spent = self.spent_today_gwei.load(Ordering::Relaxed);
        spent + estimated_gas_gwei <= self.daily_limit_gwei
    }
    fn record_spend(&self, gas_gwei: u64) {
        self.spent_today_gwei.fetch_add(gas_gwei, Ordering::Relaxed);
    }
}
```

### 14.3 BGT Proceeds Protocol

Any BGT accumulated as a byproduct of PoL LP positions is converted to HONEY or USDC within the same session it is received. The conversion path is BGT → iBGT (via Infrared) → HONEY. Do not hold BGT across sessions. The rule is: no non-stablecoin proceeds held overnight.

---

## 15. Risk Register

### Risk 1 — Smart Contract Risk on Young Protocols
**Severity:** HIGH | **Probability:** MEDIUM

Berachain's DEX contracts are less battle-tested than Ethereum's. The November 2025 BEX exploit confirmed this risk is real.

**Mitigation:** Start with $10K–$50K test capital (Phase 4). Audit the Kodiak V3 flash callback ABI against canonical UniV3 before deployment. Deploy emergency pause on day one. Scale capital only after two weeks of live P&L matching modelled P&L within 20% variance.

### Risk 2 — Sandwich Attack on Arb Transactions
**Severity:** HIGH | **Probability:** MEDIUM

Berachain uses first-come-first-served transaction ordering without a native MEV protection relay.

**Mitigation:** Speed is the primary defence — sub-50ms pipeline reduces the window for other bots to react. Monitor sandwich attempts in production logs.

### Risk 3 — Spread Compression as Competition Grows
**Severity:** MEDIUM | **Probability:** HIGH (12-month horizon)

Professional MEV operators from Ethereum have deployed on Berachain.

**Mitigation:** Prioritise oracle-lag arb (V3 vs WOOFi) over pure AMM-to-AMM arb. Oracle-lag windows are structurally less compressible by fast bots.

### Risk 4 — HONEY Liquidity Depth Declining
**Severity:** MEDIUM | **Probability:** MEDIUM

BERA unlock events may pressure HONEY redemptions and pool depth.

**Mitigation:** Flash size ceiling is a runtime variable queried live via `slot0()` — never hardcoded. If one-sided depth drops below $3M on HONEY/USDC, the bot automatically falls back to 0.30% sources or skips trades.

### Risk 5 — Chain Halt
**Severity:** HIGH | **Probability:** LOW

Berachain validators halted the chain in November 2025 via emergency coordination.

**Mitigation:** If the chain produces no new blocks for 10 seconds (5 missed blocks), the bot auto-pauses and sends an alert.

### Risk 6 — Kodiak V3 Flash Swap Repayment Slippage
**Severity:** LOW-MEDIUM | **Probability:** MEDIUM

**Mitigation:** `maxRepayAmount` guard implemented in contract (Section 9.3). Conservative 0.10% repayment buffer on WBTC and WETH pools.

### Risk 7 — BGT Lock During Volatility
**Severity:** MEDIUM | **Probability:** MEDIUM

**Mitigation:** BGT proceeds conversion protocol (Section 14.3): convert all non-stablecoin proceeds within the same session. Never hold BGT overnight.

### Risk 8 — New Token Pair Rug / Malicious Contract
**Severity:** MEDIUM | **Probability:** MEDIUM (specifically for Pair 10)

**Mitigation:** Hard size cap of $500K on Pair 10 until contract is independently reviewed. Any new pool must have been live for at least 2 blocks before the bot fires on it.

---

## 16. Dependency Manifest

```toml
[package]
name    = "shrike"
version = "0.1.0"
edition = "2021"

[dependencies]
alloy              = { version = "0.3", features = ["full"] }
revm               = { version = "14", features = ["ethersdb"] }
revm-inspectors    = "0.1"
tokio              = { version = "1", features = ["full"] }
futures            = "0.3"
dashmap            = "5"
simd-json          = "0.13"
rkyv               = { version = "0.7", features = ["validation"] }
eyre               = "0.6"
tracing            = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
reqwest            = { version = "0.11", features = ["json"] }
hex                = "0.4"
once_cell          = "1"

[profile.release]
opt-level     = 3
lto           = true
codegen-units = 1
panic         = "abort"
```

---

## 17. Build Phases

### Phase 1 — Price Feed Infrastructure (Weeks 1–2)

- Read pool state directly via `eth_call` on Kodiak V2, V3, WOOFi, BrownFi
- WebSocket subscriptions to all 10 monitored pairs
- Log observed spreads with timestamps and block numbers
- Implement live depth query (`slot0()` + `liquidity()`) for all three flash source pools
- Measure: how frequently does spread exceed 0.55% / 0.65% / 0.80%?
- Measure: how many blocks does a spread persist before it closes?
- Measure: what proportion of spreads close in under one block?

Do not proceed to Phase 2 until at least 2 weeks of real spread distribution data is collected.

### Phase 2 — Backtest and Sizing Validation (Weeks 3–4)

- Replay historical Berachain blocks against the Phase 1 spread logs
- Validate binary search sizing against tick-aware quoter
- Model P&L range under optimistic, base, and pessimistic opportunity frequency
- Model competition: how often does a spread appear and close in under one block?

### Phase 3 — Contract Deployment on Testnet (Weeks 5–6)

- Deploy the complete contract (Sections 9.1–9.9) on Berachain testnet
- Confirm `uniswapV3FlashCallback` ABI matches Kodiak V3 exactly
- Measure actual gas consumption per execution path
- Test `emergencyPause` and `unpause` flows
- Test revert path: confirm atomic failure costs gas only
- Run revm simulation stack against testnet state

### Phase 4 — Live Trading (Current)

- Deploy on mainnet with test capital ($10K–$50K initial)
- Compare live execution to backtest
- Measure actual spread capture rate vs detected spread rate
- Scale capital only after live P&L matches modelled P&L within 20% variance for 2 consecutive weeks
- Increase flash swap size tier-by-tier — verify slippage assumptions hold at each step

---

## 18. Compounding Flywheel

Each infrastructure layer completed makes the next layer more valuable. Build in this sequence:

1. **Self-hosted node** → eliminates RPC latency, enables full mempool access
2. **simd-json + rkyv parsing** → block parse time drops to 1–3ms
3. **revm local simulation** → eliminate simulation RPC calls, evaluate 10× more opportunities/second
4. **Binary search V3 sizing** → correct profit estimation, eliminates costly reverts
5. **Live depth queries** → flash size matches actual pool capacity
6. **DashMap pool state** → concurrent multi-pair monitoring without lock contention
7. **Pre-signing with maxTimestamp** → execution latency drops to sub-1ms at threshold crossing
8. **WOOFi oracle monitoring** → oracle-lag arb becomes predictable rather than reactive
9. **Yul contracts + access lists** → gas savings compound on every trade
10. **Emergency pause + monitoring alerts** → operational resilience without constant supervision

None of these is a one-week build. The full stack is 6–12 months of serious engineering. Phases 1–4 get the bot extracting at a competitive level. Each layer after that widens the moat.

---

## 19. Quick Reference

| Question | Answer |
|----------|--------|
| System name | Shrike |
| Flash loan provider | Kodiak V3 Flash Swaps (`uniswapV3FlashCallback`) |
| Best flash pool for low cost | HONEY/USDC, 0.05% tier |
| Best flash pool for ETH arb | HONEY/WETH, 0.30% tier |
| Best flash pool for BTC arb | WBTC/HONEY, 0.30% tier |
| Max realistic flash size | Live depth query result; ~$5–10M historically |
| Break-even spread (cheapest pool) | 0.55% |
| Trigger threshold (HONEY/USDC) | 0.65% |
| Trigger threshold (HONEY/WETH) | 0.90% |
| Trigger threshold (WBTC/HONEY) | 1.00% |
| Is the trade held over time | No — atomic, single block |
| Gas cost per tx | ~$0.001–$0.01 |
| Best arb surface | Kodiak V3 vs WOOFi (oracle lag — widest spreads); Kodiak V2 vs V3 (highest frequency) |
| Block time | 4–6 seconds (CometBFT) |
| EVM compatible | Yes — full Solidity compatibility |
| Sizing formula | Binary search over tick-aware profit function via Kodiak V3 Quoter inside revm |
| Pool depth source | Live: `slot0()` + `liquidity()` every block — never hardcoded |
| Simulation tool | revm v14, in-process, 1–10ms |
| Transaction submission on Berachain | `eth_sendRawTransaction` to local node — no bundle relay |
| Bundle relay | Ethereum-side oracle monitoring only (Flashbots + multi-builder) |
| BEX flash loans | Permanently disabled post-November 2025 exploit |
| Sandwich protection | Speed-first pipeline; monitor sandwich rate in production logs |
| BGT proceeds | Convert to HONEY/USDC within same session — never held overnight |
| Realistic annual P&L, active bot | $500K–$5M (validate against live data before scaling) |
| Primary language | Rust (alloy 0.3, revm 14, tokio 1) |

---

## 20. Shrike Dashboard — Frontend Engineering

### 20.1 Overview

The Shrike Dashboard is a Progressive Web App (PWA) that provides real-time operational control and monitoring for the Shrike MEV bot. It is the single interface from which an operator manages the bot, monitors live opportunities, tracks P&L, and inspects latency at every pipeline stage. It is not decorative — every element on screen controls or informs a decision.

The dashboard consumes a local WebSocket server that the Rust bot exposes. No data leaves the operator's infrastructure. The PWA installs to desktop and mobile as a native-like app.

**Design language:** Deep black surfaces, monospaced data, green for active/profit, red/amber for warnings, zero visual noise. Mirrors the aesthetic of institutional trading terminals — everything is signal, nothing is decoration.

---

### 20.2 Tech Stack

| Layer | Choice | Reason |
|-------|--------|--------|
| Framework | React 18 + Vite | Fast HMR, small bundles, mature ecosystem |
| Styling | Tailwind CSS | Utility-first, no runtime CSS, consistent spacing |
| Charts | Recharts | React-native, composable, no canvas hacks needed |
| State | Zustand | Minimal boilerplate, no context hell, persists slices to localStorage |
| WebSocket | Native `WebSocket` API wrapped in a Zustand middleware | No dependencies for a simple pub/sub stream |
| PWA | Vite PWA plugin (`vite-plugin-pwa`) + Workbox | Service worker + manifest generation, offline shell |
| Fonts | IBM Plex Mono (data/numbers) + Inter (UI labels) | IBM Plex Mono is purpose-built for dense numeric data |
| Icons | Lucide React | Tree-shakeable, consistent stroke weight |
| Build | Vite 5 | Sub-second cold starts, native ESM output |

---

### 20.3 PWA Configuration

**`vite.config.ts`**

```typescript
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import { VitePWA } from 'vite-plugin-pwa'

export default defineConfig({
  plugins: [
    react(),
    VitePWA({
      registerType: 'autoUpdate',
      includeAssets: ['favicon.ico', 'shrike-icon-192.png', 'shrike-icon-512.png'],
      manifest: {
        name: 'Shrike — MEV Dashboard',
        short_name: 'Shrike',
        description: 'Berachain MEV operations dashboard',
        theme_color: '#080a0b',
        background_color: '#080a0b',
        display: 'standalone',
        orientation: 'landscape-primary',
        icons: [
          { src: 'shrike-icon-192.png', sizes: '192x192', type: 'image/png' },
          { src: 'shrike-icon-512.png', sizes: '512x512', type: 'image/png', purpose: 'any maskable' },
        ],
      },
      workbox: {
        globPatterns: ['**/*.{js,css,html,ico,png,svg,woff2}'],
        runtimeCaching: [
          {
            urlPattern: /^ws:/,
            handler: 'NetworkOnly', // WebSocket — never cache
          },
        ],
      },
    }),
  ],
})
```

**`public/manifest.json`** is auto-generated by the plugin. The `display: standalone` flag makes the PWA behave as a native app when installed. `orientation: landscape-primary` locks the dashboard to landscape on mobile — the data density requires it.

---

### 20.4 WebSocket API Contract

The Rust bot exposes a local WebSocket server on `ws://127.0.0.1:9001`. All messages are JSON. The dashboard is a pure consumer — it never sends commands over WebSocket (control actions go through a separate REST endpoint).

**Message types the bot emits:**

```typescript
// Sent every block (every block)
type BlockUpdate = {
  type: 'block'
  blockNumber: number
  timestamp: number          // unix ms
  pipelineMs: number         // total end-to-end latency this block
  stages: {
    propagation: number
    parse: number
    depthQuery: number
    binSearch: number
    revmSim: number
    sign: number
    submit: number
  }
}

// Sent when a pair's spread changes materially (>0.05% delta)
type SpreadUpdate = {
  type: 'spread'
  pair: string               // e.g. "HONEY/USDC"
  spreadBps: number          // e.g. 71 = 0.71%
  buyDex: string
  sellDex: string
  status: 'firing' | 'simulating' | 'watching' | 'below'
  estimatedProfit: number | null  // HONEY, null if not simulated
  flashSource: 'honey_usdc' | 'honey_weth' | 'wbtc_honey' | null
  flashDepth: number         // available depth in flash pool, USD
}

// Sent on every trade execution attempt
type TradeResult = {
  type: 'trade'
  timestamp: number
  pair: string
  status: 'confirmed' | 'reverted'
  netProfit: number | null   // HONEY, null on revert
  txHash: string
  gasUsed: number
  latencyMs: number
}

// Sent every 10 seconds
type SystemStatus = {
  type: 'status'
  botState: 'hunting' | 'paused' | 'error'
  nodeConnected: boolean
  mempoolLive: boolean
  revmReady: boolean
  contractPaused: boolean
  gasBudgetUsedPct: number   // 0–100
  chainHaltAlert: boolean
}
```

---

### 20.5 State Architecture (Zustand)

```typescript
// stores/useShrikeStore.ts
import { create } from 'zustand'
import { persist } from 'zustand/middleware'

interface ShrikeState {
  // Live data
  currentBlock:    number
  pipelineMs:      number
  pipelineStages:  Record<string, number>
  spreads:         Record<string, SpreadUpdate>
  systemStatus:    SystemStatus | null
  trades:          TradeResult[]          // capped at 500 entries

  // Derived / session
  sessionPnl:      number
  tradeCount:      number
  winCount:        number

  // Controls
  wsConnected:     boolean

  // Actions
  applyBlock:      (b: BlockUpdate) => void
  applySpread:     (s: SpreadUpdate) => void
  applyTrade:      (t: TradeResult) => void
  applyStatus:     (s: SystemStatus) => void
  setWsConnected:  (v: boolean) => void
}

export const useShrikeStore = create<ShrikeState>()(
  persist(
    (set, get) => ({
      currentBlock:   0,
      pipelineMs:     0,
      pipelineStages: {},
      spreads:        {},
      systemStatus:   null,
      trades:         [],
      sessionPnl:     0,
      tradeCount:     0,
      winCount:       0,
      wsConnected:    false,

      applyBlock: (b) => set({
        currentBlock:   b.blockNumber,
        pipelineMs:     b.pipelineMs,
        pipelineStages: b.stages,
      }),

      applySpread: (s) => set((state) => ({
        spreads: { ...state.spreads, [s.pair]: s },
      })),

      applyTrade: (t) => set((state) => {
        const newTrades = [t, ...state.trades].slice(0, 500)
        const delta = t.status === 'confirmed' && t.netProfit ? t.netProfit : 0
        return {
          trades:     newTrades,
          sessionPnl: state.sessionPnl + delta,
          tradeCount: state.tradeCount + 1,
          winCount:   t.status === 'confirmed' ? state.winCount + 1 : state.winCount,
        }
      }),

      applyStatus:    (s) => set({ systemStatus: s }),
      setWsConnected: (v) => set({ wsConnected: v }),
    }),
    {
      name: 'shrike-session',
      partialize: (s) => ({
        trades:     s.trades,
        sessionPnl: s.sessionPnl,
        tradeCount: s.tradeCount,
        winCount:   s.winCount,
      }),
    }
  )
)
```

Only trade history and P&L persist to localStorage. All live data (spreads, pipeline stats) is ephemeral — rebuilt from the WebSocket stream on reconnect.

---

### 20.6 WebSocket Provider

```typescript
// providers/WsProvider.tsx
import { useEffect, useRef } from 'react'
import { useShrikeStore } from '../stores/useShrikeStore'

const WS_URL = import.meta.env.VITE_WS_URL ?? 'ws://127.0.0.1:9001'
const RECONNECT_DELAY_MS = 2000

export function WsProvider({ children }: { children: React.ReactNode }) {
  const ws        = useRef<WebSocket | null>(null)
  const store     = useShrikeStore.getState()
  const reconnect = useRef<ReturnType<typeof setTimeout>>()

  const connect = () => {
    if (ws.current?.readyState === WebSocket.OPEN) return

    ws.current = new WebSocket(WS_URL)

    ws.current.onopen = () => {
      store.setWsConnected(true)
      clearTimeout(reconnect.current)
    }

    ws.current.onmessage = (e) => {
      const msg = JSON.parse(e.data)
      switch (msg.type) {
        case 'block':  store.applyBlock(msg);  break
        case 'spread': store.applySpread(msg); break
        case 'trade':  store.applyTrade(msg);  break
        case 'status': store.applyStatus(msg); break
      }
    }

    ws.current.onclose = () => {
      store.setWsConnected(false)
      reconnect.current = setTimeout(connect, RECONNECT_DELAY_MS)
    }

    ws.current.onerror = () => ws.current?.close()
  }

  useEffect(() => {
    connect()
    return () => {
      clearTimeout(reconnect.current)
      ws.current?.close()
    }
  }, [])

  return <>{children}</>
}
```

Auto-reconnects with a block-cadence delay. The UI shows a disconnected banner when `wsConnected` is false.

---

### 20.7 Control REST API

Bot control actions (pause, unpause, set MIN_PROFIT, adjust gas budget) go through a separate HTTP server exposed by the bot on `http://127.0.0.1:9002`. The WebSocket is read-only.

```typescript
// api/botControl.ts
const BASE = import.meta.env.VITE_API_URL ?? 'http://127.0.0.1:9002'

export const botControl = {
  pause:    () => fetch(`${BASE}/pause`,   { method: 'POST' }),
  unpause:  () => fetch(`${BASE}/unpause`, { method: 'POST' }),
  setMinProfit: (honey: number) =>
    fetch(`${BASE}/config`, {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ min_profit_honey: honey }),
    }),
  setGasBudget: (dailyGwei: number) =>
    fetch(`${BASE}/config`, {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ daily_gas_budget_gwei: dailyGwei }),
    }),
}
```

All control endpoints require a shared secret header (`X-Shrike-Token`) configured at bot startup. Never expose these endpoints beyond localhost.

---

### 20.8 Layout System

The dashboard uses a fixed three-column grid on desktop that collapses to a single-column stack on mobile. The layout never uses absolute positioning — everything is flex or grid, so the PWA renders correctly from 375px mobile up to 2560px ultrawide.

```
┌─────────────────────────────────────────────────────────┐
│  HEADER — Logo · Block Ticker · Status Pills · Controls  │
├──────────────┬────────────────────────┬──────────────────┤
│              │                        │                  │
│   SIDEBAR    │     CENTER PANEL       │   RIGHT PANEL    │
│   220px      │     flex: 1            │   260px          │
│              │                        │                  │
│ Navigation   │ Stat Row (5 cards)     │ Bot Status       │
│ Pair Cards   │ Pipeline Flow          │ Flash Sources    │
│ (5 active pairs)   │ Latency Grid           │ Risk Monitor     │
│              │ Opportunity Table      │ Trade Log        │
│              │ P&L Chart              │ Quick Actions    │
│              │ Spread Heatmap         │                  │
└──────────────┴────────────────────────┴──────────────────┘
```

**Responsive breakpoints:**

| Breakpoint | Layout |
|------------|--------|
| `< 640px` (mobile) | Single column. Sidebar collapses to a bottom sheet. Right panel moves below center. |
| `640px – 1024px` (tablet) | Two columns: sidebar hidden behind hamburger, center + right panel stacked. |
| `≥ 1024px` (desktop) | Full three-column layout as above. |

```typescript
// Tailwind responsive classes used throughout
// lg:grid-cols-[220px_1fr_260px]   — three-column on desktop
// md:grid-cols-[1fr_260px]          — two-column on tablet
// grid-cols-1                       — single column on mobile
```

---

### 20.9 Component Inventory

Every component is a pure function. No class components. All data comes from `useShrikeStore`.

#### `<Header />`
Shows: Shrike logo, current block number, block progress bar (per-block animation), live UTC clock, bot state pill, PAUSE / RESUME button.

The PAUSE button calls `botControl.pause()` and immediately reflects the optimistic state change before the server confirms. If the API call fails, the state rolls back.

#### `<PairSidebar />`
Shows all 10 monitored pairs as cards. Each card displays: pair name, current spread %, route (buyDex → sellDex), status label. Cards sort by spread descending in real-time. Clicking a pair filters the opportunity table to that pair only.

#### `<StatRow />`
Five metric cards in a responsive grid. Metrics: Daily P&L (HONEY), Win Rate %, Avg Net/Trade, Active Opportunities, Capital Deployed (always $0 — flash only). Values animate on change using a CSS counter transition.

#### `<PipelineFlow />`
Seven stages rendered as a horizontal flow with arrows. Each stage shows: icon, stage name, last measured latency in ms. Total pipeline latency shown at right. Color-codes stages: green `< target`, amber `80–100% of target`, red `> target`.

Stage targets:

| Stage | Target |
|-------|--------|
| Block propagation | 50ms |
| Parse + detect | 3ms |
| Depth query | 1ms |
| Binary search | 5ms |
| revm simulate | 10ms |
| Sign | 0.5ms |
| IPC submit | 0.5ms |
| **E2E total** | **50ms** |

#### `<LatencyGrid />`
Eight metric cards in a 4×2 grid. Metrics: block propagation, detect→build, revm simulate, IPC submit, E2E pipeline, WOOFi oracle lead time, blocks won %, reverts today. Each card has a thin progress bar showing the metric as a percentage of its target.

#### `<OpportunityTable />`
Live-updating table of spread opportunities across all active pairs. Columns: Pair, Route, Spread %, Size, Est. Profit, Latency, Status. Rows sorted by estimated profit descending. Status tags: `FIRING` (green), `SIMULATING` (amber), `WATCHING` (blue), `BELOW MIN` (dim). Rows fade in on arrival, pulse once on status change.

#### `<PnlChart />`
Recharts `AreaChart` of cumulative session P&L over time. One data point per confirmed trade. Y-axis in HONEY. X-axis in time. Chart resets on page load (session-scoped). The area fill is a very subtle green gradient.

#### `<SpreadHeatmap />`
100-cell grid (10×10) representing the last 100 blocks. Each cell represents one block; color encodes the highest spread seen in that block: grey (< 0.55%), dark green (0.55–0.65%), green (0.65–0.80%), bright green (> 0.80%). Cells animate in from the right as new blocks arrive, pushing old cells left.

#### `<FlashSources />`
Three cards, one per flash source pool. Each shows: pool name, fee tier, live depth bar (as % of $15M ceiling), available depth in USD, break-even spread, trigger threshold. Depth bar updates every block from `SpreadUpdate.flashDepth`.

#### `<RiskMonitor />`
Key-value list of risk indicators. Items: contract audit status, sandwich rate (last 50 trades), chain blocks missed, HONEY pool depth vs $3M floor, BGT held overnight, new tokens pending review. Each item color-coded: green (OK), amber (warning), red (action needed).

#### `<TradeLog />`
Scrollable list of last 500 trade results. Each entry: timestamp, pair, status (confirmed/reverted), net profit or REVERT label. New entries appear at the top with a brief highlight flash. Confirmed entries show profit in green; reverts are dim grey.

#### `<QuickActions />`
Four buttons: View Grey Paper (opens this document), Analyze Opportunities, Oracle Check, Risk Check. On mobile these are full-width. Each button is a `<button>` element — no `<a>` tags used for actions.

---

### 20.10 Color Tokens

All colors are CSS custom properties defined in `index.css` and applied via Tailwind `theme.extend`.

```css
/* index.css */
:root {
  --bg-base:       #080a0b;
  --bg-surface:    #0d1010;
  --bg-raised:     #111515;
  --border-dim:    #161e14;
  --border-mid:    #2a3a28;
  --border-bright: #3a5a38;

  --green-bright:  #4cef70;   /* active, profit, status OK */
  --green-mid:     #2a6a2a;   /* depth bars, heatmap */
  --green-dim:     #1a3a1a;   /* heatmap low */
  --green-text:    #a8ff78;   /* display numbers, headers */

  --amber:         #f0c040;   /* warnings, marginal spreads */
  --red:           #ef4444;   /* errors, losses, PAUSE button */

  --text-primary:  #e0e6e0;
  --text-secondary:#7a9a76;
  --text-dim:      #405040;
  --text-muted:    #304028;

  --font-mono:     'IBM Plex Mono', monospace;
  --font-ui:       'Inter', sans-serif;
}
```

These map directly to Tailwind classes via `tailwind.config.ts`:

```typescript
theme: {
  extend: {
    colors: {
      'bg-base':      'var(--bg-base)',
      'bg-surface':   'var(--bg-surface)',
      'green-bright': 'var(--green-bright)',
      'green-text':   'var(--green-text)',
      'amber':        'var(--amber)',
      'danger':       'var(--red)',
      // ...etc
    },
    fontFamily: {
      mono: ['IBM Plex Mono', 'monospace'],
      ui:   ['Inter', 'sans-serif'],
    },
  },
}
```

---

### 20.11 Typography Rules

- **All numeric data** (spreads, latency, P&L, block numbers, gas figures): `font-mono` always. No exceptions.
- **Labels, section headers, navigation**: `font-ui`, weight 400 or 500 only.
- **Status tags / badges**: `font-mono`, size 10px, uppercase, letter-spacing 0.1em.
- **Minimum font size**: 10px. Nothing smaller renders on mobile.
- **Numbers change color to communicate state**, never change size. A 0.40% spread and a 1.88% spread use the same font size; the color carries the meaning.

---

### 20.12 Real-Time Update Strategy

Aggressive re-rendering on a per-block cadence is acceptable because:

1. React's reconciler only patches DOM nodes that changed.
2. Zustand's selector subscriptions mean a `SpreadUpdate` for BERA/HONEY only re-renders components that subscribe to that pair's slice — not the entire dashboard.
3. The Recharts `PnlChart` only re-renders when a new trade arrives (not every block).

**What updates every block (2s):** Block number, pipeline timings, latency grid, spread values, flash depth bars.

**What updates on trade:** P&L total, win rate, trade log, stat row.

**What updates every 10s:** System status, risk monitor.

This stratification prevents unnecessary re-renders on stable data while keeping the critical path (spreads, pipeline) at maximum refresh rate.

---

### 20.13 Mobile Considerations

The dashboard is designed for desktop-primary operation. On mobile, the layout provides monitoring capability — not full control. The following rules apply for screens `< 640px`:

- Sidebar collapses. A floating button reveals a bottom sheet with pair cards.
- Right panel moves below the center panel.
- Stat row becomes a 2×3 grid instead of 1×5.
- Opportunity table shows only: Pair, Spread, Status. Other columns are hidden (`hidden sm:table-cell`).
- Pipeline flow becomes a vertical list instead of a horizontal chain.
- All touch targets are minimum 44×44px.
- The PAUSE button is always visible in the header regardless of screen size.
- Font sizes do not drop below 11px on any screen size.

---

### 20.14 Offline Behaviour

When the WebSocket disconnects (node offline, network loss), the dashboard:

1. Shows a persistent red banner: `NODE DISCONNECTED — data frozen`.
2. Stops all real-time animations (block progress bar freezes).
3. Retains last known spread and pipeline values, clearly marked as stale with a dim overlay.
4. Auto-reconnects silently in the background every block.
5. On reconnect, banner clears and live data resumes — no page reload needed.

The PWA service worker caches the application shell. The dashboard loads and shows historical trade data even when the bot node is unreachable.

---

### 20.15 Security

- Dashboard is served from `localhost` only. Never expose over a public network.
- The REST control API (`9002`) requires `X-Shrike-Token` on every request. The token is set at bot startup and stored in browser `sessionStorage` — cleared when the tab closes.
- WebSocket is read-only — no commands accepted on `9001`.
- No external analytics, no telemetry, no third-party scripts. The dashboard loads zero external resources at runtime (fonts are bundled at build time via `@fontsource`).
- Content Security Policy header set by the Vite dev server and production Nginx config:

```
Content-Security-Policy:
  default-src 'self';
  script-src 'self';
  style-src 'self' 'unsafe-inline';
  connect-src 'self' ws://127.0.0.1:9001 http://127.0.0.1:9002;
  img-src 'self' data:;
  font-src 'self';
```

---

### 20.16 Build and Deployment

```bash
# Install dependencies
npm install

# Development (HMR, connects to local bot)
npm run dev

# Production build (outputs to dist/)
npm run build

# Preview production build locally
npm run preview

# Serve via Nginx (production)
# nginx.conf serves dist/ at http://127.0.0.1:3000
# PWA installable from this origin
```

**Environment variables (`.env.local`):**

```
VITE_WS_URL=ws://127.0.0.1:9001
VITE_API_URL=http://127.0.0.1:9002
VITE_API_TOKEN=your_secret_token_here
```

The `VITE_API_TOKEN` is embedded in the build at compile time. Rotate it by rebuilding. Do not commit `.env.local` to version control.

---

### 20.17 Rust WebSocket Server (Bot Side)

The Rust bot exposes the dashboard WebSocket server using `tokio-tungstenite`. The server is a broadcast channel — every connected dashboard client receives the same stream.

```rust
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;
use tokio::sync::broadcast;

async fn run_ws_server(
    mut rx: broadcast::Receiver<String>,
) -> eyre::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:9001").await?;

    loop {
        let (stream, _) = listener.accept().await?;
        let rx = rx.resubscribe();

        tokio::spawn(async move {
            let ws = accept_async(stream).await.unwrap();
            let (mut write, _read) = ws.split();

            loop {
                match rx.recv().await {
                    Ok(msg) => {
                        if write.send(Message::Text(msg)).await.is_err() { break; }
                    }
                    Err(_) => break,
                }
            }
        });
    }
}
```

The broadcast channel sender is called from every part of the bot that produces dashboard-relevant data: the block handler (emits `BlockUpdate`), the spread detector (emits `SpreadUpdate`), the trade executor (emits `TradeResult`), and the status monitor (emits `SystemStatus`).

```rust
// In block handler:
let msg = serde_json::to_string(&BlockUpdate {
    r#type: "block".into(),
    block_number: block.number,
    timestamp: block.timestamp,
    pipeline_ms: pipeline_timer.elapsed_ms(),
    stages: pipeline_timer.stage_breakdown(),
})?;
ws_tx.send(msg).ok(); // ws_tx: broadcast::Sender<String>
```

---

### 20.18 Dashboard Build Phases

The dashboard is built in parallel with the bot — it does not block Phase 1–4 bot development. However, certain bot components must exist before the corresponding dashboard panels are useful.

| Dashboard Panel | Bot Dependency | Available From |
|----------------|---------------|----------------|
| Block ticker | Block subscription | Phase 1 |
| Pair spread cards | Price feed infrastructure | Phase 1 |
| Latency grid | Pipeline timing instrumentation | Phase 2 |
| Opportunity table | Spread threshold detection | Phase 2 |
| Flash source depth bars | Live depth query (`slot0`) | Phase 2 |
| Pipeline flow timing | Per-stage timer in bot | Phase 2 |
| P&L chart | Trade execution engine | Phase 4 |
| Trade log | Trade executor + result emission | Phase 4 |
| revm simulation status | revm integration | Phase 3 |
| Emergency pause button | REST control API | Phase 3 |

The dashboard can be developed against a mock WebSocket server that replays recorded bot output before the real bot is ready.

---

### 20.19 Dashboard Quick Reference

| Question | Answer |
|----------|--------|
| PWA framework | React 18 + Vite + `vite-plugin-pwa` |
| Styling | Tailwind CSS |
| Charts | Recharts |
| State | Zustand with localStorage persistence for trade history |
| Data transport | WebSocket `ws://127.0.0.1:9001` (read-only) |
| Control transport | REST `http://127.0.0.1:9002` (write) |
| Font for data | IBM Plex Mono |
| Font for UI | Inter |
| Primary accent color | `#4cef70` (green) — active, profit, OK |
| Warning color | `#f0c040` (amber) |
| Error / loss color | `#ef4444` (red) |
| Background | `#080a0b` |
| Surface | `#0d1010` |
| Mobile support | Yes — responsive, portrait collapses to monitoring-only mode |
| Offline support | Yes — service worker caches app shell; stale banner shown |
| External network calls at runtime | None |
| Build output | Static files in `dist/` — served by local Nginx |
| Update strategy | `autoUpdate` — service worker silently updates in background |

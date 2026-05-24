# SHRIKE — Berachain MEV Arbitrage Bot

**Version:** v2.3  
**Chain:** Berachain (chain ID 80094)  
**Strategy:** Flash-loan cross-DEX arbitrage — 5 active pairs + 3-hop cycle execution

---

## Architecture

```
bot/crates/
├── bot/        Block loop, 2-pool and 3-hop arb executors
├── core/       Shared types, Addresses, BotParams
├── executor/   Calldata builder, PreSignEngine, access lists, tx submit
├── feeds/      Pool price feeds — KodiakV3, KodiakV2, WooFi, BrownFi
├── depth/      Flash pool depth from L + sqrtPriceX96
├── sim/        eth_call pre-simulation + quoter
├── sizing/     Position optimizer — AMM binary search + WooFi PMM linear model
├── risk/       RevertTracker (SQLite), GasBudget, BGT alerts, Watchdog
├── api/        REST API — pause/unpause + live parameter hot-patch
├── router/     Bellman-Ford graph over full pool universe
├── oracle/     WooFi oracle monitor
├── state/      Pool state DashMap
├── node/       WebSocket connection + mempool subscription
└── ws/         Dashboard WebSocket push server

contracts/
├── src/ShrikeArb.sol       Flash-arb execution contract
├── test/ShrikeArb.t.sol    Foundry test suite
├── script/Deploy.s.sol     Deployment script
└── script/Verify.s.sol     Post-deploy verification
```

---

## Quick Start

### 1. Deploy the contract

```bash
cd contracts
forge install foundry-rs/forge-std --no-git
cp ../.env.example ../.env
# Fill in DEPLOYER_PRIVATE_KEY, PROFIT_WALLET_ADDRESS, HONEY_TOKEN,
# KODIAK_V3_ROUTER, flash pool addresses, MIN_PROFIT_HONEY_WEI

forge script script/Deploy.s.sol \
  --rpc-url $BERACHAIN_HTTP_URL \
  --broadcast \
  --verify \
  --chain berachain

# Copy printed ARB_CONTRACT_ADDRESS into .env
```

### 2. Complete .env

```bash
# Set all pool, token, and protocol addresses — see .env.example for full list
# Set API_TOKEN=$(openssl rand -hex 32)
# Set BOT_PRIVATE_KEY and PROFIT_WALLET_ADDRESS
```

### 3. Build and run

```bash
# Bot only
cd bot && cargo build --release
./bot/target/release/shrike-bot

# Full stack (bot + contracts + dashboard)
./scripts/build.sh
```

---

## Active Pairs

| Pair       | Tier | Buy DEX  | Sell DEX | Flash Source  | Min Spread |
|------------|------|----------|----------|---------------|------------|
| HONEY/USDC | 1    | KodiakV3 | WooFi    | HONEY/USDC    | 65 bps     |
| HONEY/WETH | 1    | KodiakV3 | WooFi    | HONEY/WETH    | 90 bps     |
| WBTC/HONEY | 1    | KodiakV3 | WooFi    | WBTC/HONEY    | 100 bps    |
| BERA/HONEY | 2    | KodiakV3 | BEX      | HONEY/USDC    | 75 bps     |
| iBGT/HONEY | 3    | KodiakV3 | BrownFi  | HONEY/USDC    | 85 bps     |

3-hop routes:
- **HONEY → USDC → WETH → HONEY** (KodiakV3 / KodiakV3 / BrownFi)
- **HONEY → BERA → USDC → HONEY** (KodiakV3 / KodiakV2 / WooFi)

All WooFi sell legs route through `WOOFI_WOO_PP`. WooFi pairs use oracle-based linear pricing in the optimizer — not constant-product.

---

## Environment Variables

Copy `.env.example` → `.env` before running. All required vars must be set.

### Required

```
BOT_PRIVATE_KEY         Execution wallet private key
PROFIT_WALLET_ADDRESS   Where net profit is swept after each arb
ARB_CONTRACT_ADDRESS    Deployed ShrikeArb.sol address
KODIAK_V3_ROUTER        Kodiak V3 SwapRouter address
CHAIN_ID                80094
BERA_WS_URL             ws://127.0.0.1:8546
MIN_PROFIT_HONEY_WEI    Absolute profit floor per arb (in HONEY wei)
DAILY_GAS_BUDGET_GWEI   Daily gas cap — alerts at 90%, blocks at 100%
MAX_PRIORITY_FEE_GWEI   EIP-1559 tip
API_TOKEN               Bearer token for /api/* endpoints

# Token addresses: HONEY_TOKEN, USDC_TOKEN, WETH_TOKEN, WBTC_TOKEN, BERA_TOKEN, IBGT_TOKEN
# Pool addresses:  HONEY_USDC_POOL, HONEY_WETH_POOL, WBTC_HONEY_POOL, BERA_HONEY_POOL,
#                  IBGT_HONEY_POOL, WETH_USDC_POOL, BERA_USDC_POOL, WETH_BERA_POOL
# Protocol:        KODIAK_V3_QUOTER, WOOFI_WOO_PP, BROWNFI_POOL, BEX_BERA_HONEY_POOL
```

### Optional (defaults shown)

```
MAX_CONCURRENT_TRADES=1       Semaphore for concurrent arb tasks
FLASH_RESERVE_PCT=90          % of live pool depth to borrow
BUNDLE_BLOCK_LOOKAHEAD=3      Submit bundles targeting N+1 through N+lookahead
USE_ACCESS_LISTS=true         Attach EIP-2930 access lists
MAX_DAILY_LOSS_HONEY_WEI=...  Auto-pause circuit breaker
GAS_COST_HONEY_WEI=500000000000000
API_PORT=3030
STATE_DB_PATH=shrike_state.db
RUST_LOG=info,shrike=debug
# STBERA_BERA_POOL / STBERA_TOKEN — optional, not used in active pair set
```

---

## REST API

All endpoints require `X-Shrike-Token: <API_TOKEN>`. Listens on `127.0.0.1:API_PORT` only.

| Method  | Path          | Description                               |
|---------|---------------|-------------------------------------------|
| `POST`  | `/pause`      | Pause all trading immediately             |
| `POST`  | `/unpause`    | Resume trading                            |
| `GET`   | `/api/params` | Read current live parameters              |
| `PATCH` | `/api/params` | Hot-patch any live parameter (no restart) |

`PATCH /api/params` body — all fields optional:

```json
{
  "min_profit_honey_wei":     "500000000000000000",
  "daily_gas_budget_gwei":    500000000,
  "max_priority_fee_gwei":    2,
  "max_concurrent_trades":    1,
  "bundle_block_lookahead":   3,
  "use_access_lists":         true,
  "flash_reserve_pct":        90
}
```

---

## Contract Security Model

`ShrikeArb.sol` security properties:

- **Owner-only execution** — `executeArb` and `executeArb3Hop` revert for any non-owner caller.
- **Flash pool whitelist** — `approvedFlashPools` mapping; only registered pools can trigger the callback.
- **`_pendingFlashPool` guard** — set before the flash call, cleared at callback entry. Callback reverts if called outside an active flash sequence.
- **`amount1 == 0` enforcement** — contract only supports token0 borrows. Enforced at execute time to prevent silent fee-underrepayment if amount1 were ever nonzero.
- **`nonReentrant` on execute functions only** — not on the callback (intentional; applying it to both would deadlock every trade since the callback fires synchronously inside the execute stack frame).
- **ERC20 return-value checks** — all `transfer` and `approve` calls go through `_safeTransfer`/`_safeApprove` helpers that `require(ok)`.
- **Explicit fee tiers** — swap fees passed as parameters, never derived from token direction.
- **Deadline guard** — `block.timestamp <= deadline` checked in modifier and inside callback.
- **`minProfit` slippage guard** — on-chain profit check before sweeping to `profitWallet`.
- **Emergency pause** — `emergencyPause()` / `unpause()` owner-only.
- **Immutable `profitWallet`** — set at construction, cannot be changed.
- **No `receive()`** — contract rejects native BERA.

---

## Sizing Model

**V2/V3 pools:** binary search (24 iterations, ~1 ppm precision) over constant-product `x*y=k` output model.

**WooFi pools:** oracle-priced PMM — output is linear, not curve-shaped. Profit grows monotonically with input size up to the flash capital limit. Optimizer skips binary search and returns `max_input` directly when the WooFi sell leg is profitable at that size.

Flash borrow size is capped to `FLASH_RESERVE_PCT` (default 90%) of live pool depth, computed via the Uniswap V3 formula from `liquidity` and `sqrtPriceX96`.

---

## Pre-Submission Simulation

Every trade is simulated via `eth_call` against current node state before signing. A revert aborts — no transaction is submitted unless it can be verified onchain first.

---

## Security Notes

- `BOT_PRIVATE_KEY` is wrapped in `secrecy::SecretString` immediately on load.
- `Debug` on `Addresses` and `BotParams` elides sensitive fields.
- API server binds `127.0.0.1` only; all state-changing endpoints require bearer auth.
- `.gitignore` covers `.env`, `target/`, `*.db`, `*.log`, `*.ipc`.

---

## Monitoring

- **Telegram** — `/status`, `/pause`, `/unpause`, `/balance` via configured bot
- **Watchdog** — auto-pauses on chain halt (>10 s no block), high revert rate (>20%), daily loss limit breach
- **BGT alerts** — two-tier threshold with PagerDuty escalation
- **Presign hit rate** — logged at `debug` level per invalidation (nonce advance or >500 ms age)
- **Profit tracking** — real net profit parsed from `ArbExecuted` event log on every confirmed receipt

---

## Testing

```bash
# Solidity
cd contracts && forge test -vvv

# Fork test against mainnet state (required before deploy)
forge test --fork-url $BERACHAIN_HTTP_URL

# Rust
cd bot && cargo test
```

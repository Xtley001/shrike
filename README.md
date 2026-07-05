# SHRIKE

_Flash-loan cross-DEX arbitrage bot for Berachain — Rust hot path, Solidity execution contract._

[![Chain](https://img.shields.io/badge/chain-Berachain%2080094-orange)](https://berachain.com)
[![Status](https://img.shields.io/badge/status-pre--production-yellow)](./update-report.md)
[![Audit](https://img.shields.io/badge/audit-none-red)](#security)
[![Grey Paper](https://img.shields.io/badge/docs-grey%20paper-blue)](./docs/SHRIKE-MEV-Grey-Paper-v3.md)

SHRIKE watches Kodiak V3/V2, WooFi, BrownFi, and BEX pools on Berachain, flash-borrows capital, and executes cross-DEX arbitrage atomically through a single owner-gated contract. The Rust workspace runs the block loop, sizing, simulation, and risk controls; `ShrikeArb.sol` performs the flash swap and enforces per-leg slippage and a profit floor on-chain. For the full strategy and mechanism design, see the [grey paper](./docs/SHRIKE-MEV-Grey-Paper-v3.md).

> **Current state:** the recent audit-remediation pass is recorded in [`CHANGELOG.md`](./CHANGELOG.md); remaining work is tracked in [`TODO.md`](./TODO.md). Confirm `cargo build --release` and `forge build` on your host before use.

## Contents

- [Architecture](#architecture)
- [Quickstart](#quickstart)
- [Active pairs](#active-pairs)
- [Configuration](#configuration)
- [REST API](#rest-api)
- [Sizing model](#sizing-model)
- [Security](#security)
- [Monitoring](#monitoring)
- [Testing](#testing)

## Architecture

```
bot/crates/
├── bot/        # block loop, 2-pool and 3-hop arb executors
├── core/       # shared types, Addresses, BotParams
├── executor/   # calldata builder, PreSignEngine, access lists, tx submit
├── feeds/      # pool price feeds — KodiakV3/V2, WooFi, BrownFi, BEX
├── depth/      # flash-pool depth from liquidity + sqrtPriceX96
├── sim/        # eth_call pre-simulation + on-chain quoter
├── sizing/     # position optimizer — AMM binary search + WooFi PMM model
├── risk/       # RevertTracker (SQLite), GasBudget, BGT alerts, Watchdog
├── node/       # IPC-first (WS fallback) connection + mempool subscription
├── api/        # REST API — pause/unpause + live parameter hot-patch
├── router/     # Bellman-Ford route discovery      (present, not yet wired)
├── oracle/     # WooFi oracle monitor              (present, not yet wired)
├── state/      # global pool-state map             (superseded by bot DashMap)
└── ws/         # dashboard WebSocket push server    (present, not yet wired)

contracts/
├── src/ShrikeArb.sol       # flash-arb execution contract
├── test/ShrikeArb.t.sol    # Foundry test suite
└── script/Deploy.s.sol     # deployment script
```

The `router`, `oracle`, `state`, and `ws` crates compile but are not yet dependencies of the bot. See [`TODO.md`](./TODO.md) for the wiring plan.

## Quickstart

Deploy the contract:

```bash
cd contracts
forge install foundry-rs/forge-std --no-git
cp .env.example .env          # fill DEPLOYER_PRIVATE_KEY, PROFIT_WALLET_ADDRESS,
                              # HONEY_TOKEN, KODIAK_V3_ROUTER, BEX_VAULT,
                              # flash pool addresses, MIN_PROFIT_HONEY_WEI
forge script script/Deploy.s.sol --rpc-url $BERACHAIN_HTTP_URL --broadcast --verify --chain berachain
```

Build and run the bot:

```bash
cd bot && cargo build --release
./target/release/shrike-bot
```

## Active pairs

| Pair | Tier | Buy DEX | Sell DEX | Flash source | Min spread |
|---|---|---|---|---|---|
| HONEY/USDC | 1 | KodiakV3 | WooFi | HONEY/USDC | 65 bps |
| HONEY/WETH | 1 | KodiakV3 | WooFi | HONEY/WETH | 90 bps |
| WBTC/HONEY | 1 | KodiakV3 | WooFi | WBTC/HONEY | 100 bps |
| BERA/HONEY | 2 | KodiakV3 | BEX | HONEY/USDC | 75 bps |
| iBGT/HONEY | 3 | KodiakV3 | BrownFi | HONEY/USDC | 85 bps |

Three-hop routes: `HONEY→USDC→WETH→HONEY` and `HONEY→BERA→USDC→HONEY`.

> **Execution caveats (see [`TODO.md`](./TODO.md)):** the WBTC/HONEY tier needs the numéraire fix before it sizes correctly, and BERA/HONEY (BEX) needs the real `bytes32` poolId before it can execute. Both are monitor-only until then.

## Configuration

Copy `.env.example` → `.env`. All required vars must be set; the bot exits on startup if any is missing.

### Required

| Variable | Meaning |
|---|---|
| `BOT_PRIVATE_KEY` | Execution wallet key (wrapped in `SecretString` on load) |
| `PROFIT_WALLET_ADDRESS` | Where net profit is swept |
| `ARB_CONTRACT_ADDRESS` | Deployed `ShrikeArb.sol` address |
| `KODIAK_V3_ROUTER`, `BEX_VAULT` | Router / Balancer-fork vault |
| `CHAIN_ID` | `80094` |
| `BERA_WS_URL` | Node WebSocket endpoint |
| `MIN_PROFIT_HONEY_WEI` | Absolute profit floor per arb |
| `DAILY_GAS_BUDGET_GWEI` | Daily gas cap (alerts 90%, blocks 100%) |
| `API_TOKEN`, `TELEGRAM_BOT_TOKEN`, `TELEGRAM_CHAT_ID` | API auth + alert channel |

Token and pool addresses are enumerated in `.env.example`.

### Optional (defaults shown)

| Variable | Default | Meaning |
|---|---|---|
| `BERA_IPC_PATH` | _(unset)_ | IPC socket — preferred over WS when present (~0.1 ms) |
| `MAX_CONCURRENT_TRADES` | `1` | In-flight arb tasks (keep 1 until nonce discipline is proven) |
| `FLASH_RESERVE_PCT` | `90` | % of live pool depth to borrow |
| `USE_ACCESS_LISTS` | `true` | Attach EIP-2930 access lists |
| `MAX_DAILY_LOSS_HONEY_WEI` | — | Auto-pause circuit breaker |
| `API_PORT` | `3030` | REST API port (binds `127.0.0.1` only) |

## REST API

All endpoints require `X-Shrike-Token: <API_TOKEN>` and bind `127.0.0.1` only.

| Method | Path | Description |
|---|---|---|
| `POST` | `/pause` | Pause all trading immediately |
| `POST` | `/unpause` | Resume trading |
| `GET` | `/api/params` | Read current live parameters |
| `PATCH` | `/api/params` | Hot-patch live parameters (no restart) |

## Sizing model

- **V2/V3 pools** — binary search (24 iterations, ~1 ppm precision) over the constant-product output model.
- **WooFi pools** — the sell leg is priced with WooFi's oracle-linear model, but the buy leg is a convex AMM, so net profit is concave with an interior maximum. The optimizer runs the **same binary search** for WooFi sells (it does not return `max_input`). This was corrected in the H4 fix.

Flash borrow size is capped to `FLASH_RESERVE_PCT` of live pool depth, computed from `liquidity` and `sqrtPriceX96`.

Every trade is simulated via `eth_call`/`eth_estimateGas` against current node state before signing. A simulated revert aborts the trade — nothing is broadcast that cannot be executed on-chain first.

## Security

This code has **not been audited**. Do not run it against real capital without your own review and a mainnet-fork test of a full arb.

`ShrikeArb.sol` enforces owner-only execution, a flash-pool whitelist, a `_pendingFlashPool` re-entrancy guard cleared at callback entry, `amount1 == 0` enforcement, per-leg `minAmountOut` floors, a deadline in both the modifier and the callback, `_safe*` return-value checks, an immutable `profitWallet`, and no `receive()`. See [`SECURITY.md`](./SECURITY.md) for the full model and the disclosure policy; known follow-ups are in [`TODO.md`](./TODO.md).

## Monitoring

- **Telegram** — `/status`, `/pause`, `/unpause`, `/balance`.
- **Watchdog** — auto-pauses on chain halt (>10 s no block), high revert rate (>20%), or daily-loss breach.
- **BGT alerts** — two-tier threshold with PagerDuty escalation.
- **Profit tracking** — net profit parsed from the `ArbExecuted` event on every confirmed receipt.

## Testing

```bash
cd contracts && forge test -vvv
forge test --fork-url $BERACHAIN_HTTP_URL   # required before deploy
cd ../bot && cargo test
```

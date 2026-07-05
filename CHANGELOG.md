# SHRIKE Changelog

## v2.4 — July 2026

_Audit remediation pass. Remaining work is tracked in [`TODO.md`](./TODO.md)._

### Fixed
- **Build: all compile blockers (C1–C8) resolved** — stray brace in `ShrikeArb.sol`, undefined `buy_sqrt_price_x96`, non-compiling revm simulator, sim call sites, access-list builder call, `send_alert` arity, unimported `error!`, and the deploy-script `bexVault` argument.
- **Build: four additional blockers** — invalid alloy feature names (`transports-*` → `transport-*`), stale `ProviderBuilder::on_ws` (→ `connect_ws`/`connect_ipc` for alloy 2.1), `shrike_depth`/`shrike_node` extern-name mismatches, and a dangling `revm` manifest reference.
- **Sim: revm dependency dropped** — replaced with a correct `eth_call`/`eth_estimateGas` simulator over alloy; removes the false "no network round-trip" claim.
- **Risk: daily-loss circuit breaker now fires (H1)** — reverted-tx gas cost is recorded to `daily_loss_wei`.
- **Sizing: WooFi sells now binary-searched (H4)** — no longer sized at `max_input`; the true interior optimum is found.
- **Executor: presigned-tx nonce race closed (H6)** — the embedded nonce is claimed atomically via `compare_exchange`.
- **Node: IPC-first hot path wired (H7)** — provider routed through `connect()` (`BERA_IPC_PATH`, WS fallback).
- **Latency: `refresh_pool_states` parallelized (M1)** — per-pool reads overlap via `join_all`.

### Removed
- **Executor: dead `submit_to_eth_builders`** (Berachain has no bundle relay) and the unused `alert_if_bgt_threshold_exceeded` helper (M2).

### Changed
- **Config: `max_concurrent_trades` default 2 → 1** — matches the README and H6 guidance.

### Deferred (tracked in `TODO.md`)
- H2 (decimal numéraire), H3 (oracle front-run pipeline), H5 (BEX `bytes32` poolId), M3–M6.

---

## v2.3 — May 2026

### Critical fixes
- **Contract: `_deriveV3Router()` removed** — hardcoded address was invalid on Berachain. `v3Router` is now a constructor argument. Deploy script reads `KODIAK_V3_ROUTER` from env.
- **Contract: `_otherToken()` removed** — called `token0()` on WooFi/BEX/BrownFi which don't expose that interface, reverting every sell-leg swap. `ArbParams` now carries explicit `flashToken`/`midToken`; `ThreeHopParams` carries `tokenA`/`tokenB`/`tokenC`. `_swap()` takes an explicit `tokenOut`.
- **Bot: 5 broken pairs removed** — BERA/USDC, WETH/BERA, stBERA/BERA, WBTC/USDC, WETH/USDC had wrong token path assignments causing every execution to revert. Active launch set: HONEY/USDC, HONEY/WETH, WBTC/HONEY, BERA/HONEY, iBGT/HONEY.
- **Bot: WooFi DashMap key collision fixed** — key changed from `Address` to `(Address, Address, Address)` = `(pool, token0, token1)`. Three WooFi pairs shared one key; HONEY/WETH and WBTC/HONEY were reading the HONEY/USDC price.
- **Bot: Concurrent nonce race fixed** — `Arc<AtomicU64>` replaces per-task `get_transaction_count()`. Seeded at startup, `fetch_add(SeqCst)` per sign, resynced after every mined tx.
- **Bot: Route pool refresh gap fixed** — `refresh_pool_states` now accepts `routes: &[ThreeHopRoute]` and refreshes their pools.
- **Config: Deadline extended** — `block_timestamp + 2` → `+12`. Berachain CometBFT blocks take 4–6 s; deadline is staleness protection only.
- **Config: `GAS_COST_HONEY_WEI` default corrected** — was 1000× too high (0.5 HONEY vs actual ~0.0005 HONEY at 1 gwei × 500K gas). Default is now `500_000_000_000_000`.

### Post-audit fixes (v2.3 final)
- **Contract: `amount1 != 0` guard added** — `executeArb` and `executeArb3Hop` now revert if `amount1 != 0`. Only token0 borrows are supported; fee1 is always zero. Without this guard a nonzero `amount1` would silently under-repay the flash pool.
- **Contract: ERC20 return values checked** — all `transfer` and `approve` calls route through `_safeTransfer`/`_safeApprove` helpers that `require(ok)`.
- **Contract: `_swapV2` fee parameterised** — fee is passed from `_swap` dispatcher using the pool's fee tier (V3 format, divided by 100 to bps). Removes the hardcoded 30 bps assumption for future non-BEX V2 pools.
- **Contract: 2-pool profit floor standardised** — `proceeds < repayAmt` → `proceeds <= repayAmt`, consistent with 3-hop.
- **Contract: `amountOutMinimum: 0` comment added** — explains this is intentional; slippage protection is delegated to the `minProfit` guard in the callback.
- **Bot: stBERA env vars made optional** — `STBERA_BERA_POOL`/`STBERA_TOKEN` now default to `address(0)`. Bot starts without them.
- **Bot: Presign nonce through shared counter** — `presign_at_breakeven()` accepts `&Arc<AtomicU64>` and reads `load(SeqCst)` instead of calling `get_transaction_count` independently.
- **Bot: Presign invalidation logged** — `get_presigned()` emits a `debug!` log on stale cache eviction with reason (`nonce_advanced` / `expired`) and age in ms.
- **Bot: WooFi optimizer corrected** — `find_optimal_size` branches on `sell_dex`. WooFi pairs use `woofi_linear_output` (oracle PMM, linear pricing) and return `max_input` directly. AMM pairs continue with binary search. Systematic under/over-sizing on Tier 1 pairs is eliminated.
- **Config: `MAX_CONCURRENT_TRADES` default set to 1** — `.env.example` was set to 2 ("Phase 4 aggressive profile"). Corrected to 1 for launch.

---

## v2.2 — May 2026

Full two-round remediation. All Critical, High, and selected Medium issues resolved.

### Round 2
- Contract reentrancy deadlock fixed — `nonReentrant` removed from callback; `_pendingFlashPool` + whitelist provide equivalent safety without deadlock.
- `_swapV3` fee fixed — was hardcoded by swap direction (wrong for every pool except one). Now passed explicitly via `ArbParams`.
- Tier 1 WooFi pairs now fire — spread detector branched on `liquidity > 0`; WooFi/BEX/BrownFi have `liquidity: 0` so pairs were silently skipped. Non-V3 pairs now use `spread_from_sqrt_prices`.
- WooFi sell pool addresses fixed — were pointing to Kodiak V3 pool address.
- V2 round-trip quoter fixed — was single-leg; now quotes both legs and compares same token.
- 3-hop quoter argument layout fixed (compile error).
- API server now spawned in `main`.
- `bex_bera_honey` address added to `Addresses`.

### Round 1
- All crate import paths corrected (bot was entirely unbuildable).
- Flash depth: `pool.liquidity()` treated as token amount → replaced with correct V3 formula via `flash_source_depth()`.
- Optimizer inputs: raw `(liquidity, sqrtP)` → `token_depths()` derived reserves.
- V3 quoter: USDC-out vs HONEY-in comparison → quotes both legs, compares HONEY-out vs HONEY-in.
- `min_profit`: floating % of stale estimate → absolute `min_profit_honey_wei`.
- `wait_for_receipt`: hardcoded `U256::ZERO` → parses `ArbExecuted` event log.
- REVM sim: was proceeding on error → aborts on error.
- 3-hop executor: added REVM sim gate; fixed `send_raw_transaction` → `sign_tx`.
- Gas limits unified; `max_fee_per_gas` formula corrected; presign gas limit aligned.
- Pool refresh now `await`ed before block scan.
- WooFi price encoding corrected — `sqrt(toAmount/fromAmount) * 2^96` via f64.

---

## v2.1 — Phase 4 Initial

Concurrent execution, REVM simulation gate, EIP-2930 access lists, live parameter API, 3-hop support, Bellman-Ford router, WooFi oracle monitor.

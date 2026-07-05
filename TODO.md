# SHRIKE — Roadmap and Known Work

_Remaining engineering work after the audit-remediation pass. Each item lists why it is deferred and the concrete next step._

The compile blockers and high-severity logic bugs from the remediation pass are resolved (see [`CHANGELOG.md`](./CHANGELOG.md)). The items below are the work that remains before every tier trades unattended on bare metal.

## Contents

- [Priorities](#priorities)
- [Correctness and profit](#correctness-and-profit)
- [Latency](#latency)
- [Unwired subsystems](#unwired-subsystems)
- [Bare-metal deployment](#bare-metal-deployment)
- [Simulation backend](#simulation-backend)
- [Definition of done](#definition-of-done)

## Priorities

| Priority | Item | Blocks |
|---|---|---|
| P0 | Confirm `cargo build --release` + `forge build` on the target host | Everything |
| P0 | Fork-test one real 2-pool arb end-to-end | Trusting execution |
| P1 | Cross-decimal numéraire in sizer (H2) | WBTC/HONEY tier |
| P1 | BEX `bytes32` poolId plumbing (H5) | BERA/HONEY (BEX) tier |
| P2 | Oracle front-run pipeline (H3) | Primary edge |
| P2 | `Multicall3` batched pool reads | Per-block latency |
| P3 | Wire `router`, `oracle`, `ws` crates | Route discovery, dashboard |

## Correctness and profit

- **H2 — cross-decimal numéraire.** The sizer compares `proceeds`, `gas_cost`, and `min_profit` in raw flash-token units. For WBTC (8 decimals) this is wrong against HONEY-denominated (18-decimal) thresholds. A decimals-only fix is not enough — it needs a live price to convert both legs to one numéraire. Until then, keep the WBTC/HONEY pair monitor-only. **Next step:** land after H3's price feed; convert `proceeds` and `gas_cost` to HONEY via the live price before the `min_profit` comparison.
- **H5 — BEX `bytes32` poolId.** `_swapBex` reconstructs the Balancer poolId from an address slot (`bytes32(bytes20(pool)) >> 96`), which is not the real 32-byte poolId. **Next step:** add `BEX_BERA_HONEY_POOL_ID` config; add `buyPoolId`/`sellPoolId` `bytes32` fields to `ArbParams`; read the real poolId in `_swapBex`. Gate behind a fork test asserting `ArbExecuted`. BEX stays monitor-only until then.
- **H3 — oracle front-run pipeline.** The core edge (acting on a WooFi oracle update in the same block) is not wired. **Next step:** decode `subscribe_mempool` output for the WooFi oracle `transmit()`, compare the new price against the bot's `pool_state` map, and feed a same-block channel drained by the executor. Remove the dead global `POOL_STATE`.
- **M6 — API param persistence.** `PATCH /api/params` mutates in memory only. **Next step:** either persist to disk on write or correct the docstring to say the change is process-lifetime only.

## Latency

- **`Multicall3` batched reads.** `refresh_pool_states` already overlaps reads with `join_all` (remediation pass). A single `Multicall3.aggregate3` per block would cut it to one round trip and make every snapshot consistent to one block. **Next step:** add `sol!` bindings for `aggregate3`; batch `slot0`+`liquidity`+`getReserves`+`getPoolTokens`+`tryQuery`.
- **M3 — WooFi probe size.** `update_woofi_pool_state` probes a fixed `1e6` wei, which is dust for 18-decimal base tokens. **Next step:** carry per-token decimals in config; probe one whole base token.

## Unwired subsystems

These crates compile but are not yet bot dependencies:

- **`router`** — Bellman-Ford route discovery. Has a `petgraph` API call to fix (`find_negative_cycle`). Wiring it replaces the two hardcoded 3-hop routes with dynamic cycle discovery and enables multi-source flash selection (M4).
- **`oracle`** — WooFi oracle monitor; folds into the H3 pipeline.
- **`ws`** — dashboard WebSocket push. The bot emits no messages yet (M5).
- **`state`** — superseded by the bot's `DashMap`; delete or repurpose.

## Bare-metal deployment

Target: bot process co-located with the Berachain node for lowest inclusion latency.

- **IPC first.** Set `BERA_IPC_PATH` to the node's IPC socket. The provider already prefers IPC over WebSocket (`node::connection::connect`, ~0.1 ms vs ~1–5 ms). Set `BERA_WS_URL` as fallback.
- **Node co-location.** Run the node and bot on the same host; point `RPC_FALLBACK_URL` at a second node for failover.
- **Service files.** `infra/systemd/shrike-bot.service` restarts the process on stream loss (`RestartSec=2`). Confirm `BERA_IPC_PATH` is set in the unit's environment.
- **In-process failover (follow-up).** On primary-stream end the bot currently logs and relies on the systemd restart rather than swapping the fallback provider in-process. **Next step:** wrap the block loop so `connect_fallback()` rebinds the provider and re-subscribes without a process exit.
- **Build on the host.** The remediation pass could not run `cargo build` on the authoring machine (`rustc` `STATUS_IN_PAGE_ERROR`, a host fault). Build and test on the bare-metal target before running.

## Simulation backend

- **Current: `eth_call` / `eth_estimateGas`.** The simulator runs against the co-located node (~1–3 ms) and reverts exactly as the live tx would. This replaced a non-compiling `revm`-against-`ethers` module and removed the `revm` dependency.
- **Optional: in-process `revm`.** If sub-millisecond simulation on bare metal is wanted, reintroduce `revm 14` + `alloy` `AlloyDB` behind the same `RevmSimulator::simulate` interface, warm the state cache from the node, and benchmark against the `eth_call` path before switching. Keep `eth_call` as the correctness oracle.

## Definition of done

A tier is production-ready when:

- `cargo build --release` and `forge build` pass on the host.
- A mainnet-fork test executes one real arb on that tier and emits `ArbExecuted`.
- The sizer's numéraire matches the flash token's decimals and price.
- `eth_call` simulation passes for a live opportunity before broadcast.

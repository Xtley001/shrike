# Security Policy

## Status

This code has **not been audited**. Do not run it against real capital without your own review and a mainnet-fork test of a full arbitrage cycle.

## Reporting a vulnerability

Report suspected vulnerabilities privately to the maintainer rather than opening a public issue. Include:

- A description of the issue and its impact.
- Steps to reproduce or a proof of concept.
- The affected component (`contracts/`, `bot/`, or a specific crate).

Please allow reasonable time for a fix before any public disclosure.

## Contract security model

`ShrikeArb.sol` enforces:

- **Owner-only execution** — `executeArb` / `executeArb3Hop` revert for non-owner callers.
- **Flash-pool whitelist** — only `approvedFlashPools` can trigger the callback.
- **Re-entrancy guard** — `_pendingFlashPool` is set before the flash call and cleared at callback entry.
- **`amount1 == 0` enforcement** — only token0 borrows are supported.
- **Per-leg slippage floors** — each swap enforces a `minAmountOut`.
- **Deadline** — checked in the execute modifier and inside the callback.
- **Checked ERC20 calls** — `transfer`/`approve` route through `_safe*` helpers.
- **Immutable `profitWallet`** and no `receive()` (native BERA is rejected).

## Operational security

- `BOT_PRIVATE_KEY` is wrapped in `secrecy::SecretString` on load; `Debug` on `Addresses`/`BotParams` elides sensitive fields.
- The REST API binds `127.0.0.1` only and requires a bearer token on every state-changing endpoint.
- `.gitignore` excludes `.env`, `target/`, `*.db`, and `*.log`. Never commit a populated `.env`.

## Known follow-ups

Open security-relevant work is tracked in [`TODO.md`](./TODO.md).

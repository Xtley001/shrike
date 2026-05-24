#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# SHRIKE — Full Build Script
# Builds bot (Rust), contracts (Foundry), and dashboard (Vite)
# ─────────────────────────────────────────────────────────────────────────────
set -euo pipefail

SHRIKE_ROOT="$(cd "$(dirname "$0")/.." && pwd)"

echo "==> SHRIKE Build"

# ── Bot ───────────────────────────────────────────────────────────────────────
echo ""
echo "── [1/3] Building Rust bot (release)…"
cd "$SHRIKE_ROOT/bot"
cargo build --release
echo "    ✅ Bot binary: bot/target/release/shrike-bot"

# ── Contracts ─────────────────────────────────────────────────────────────────
echo ""
echo "── [2/3] Building Solidity contracts…"
cd "$SHRIKE_ROOT/contracts"
if [[ ! -d lib/forge-std ]]; then
    forge install foundry-rs/forge-std --no-git
fi
forge build
echo "    ✅ Contracts compiled"

# ── Dashboard ─────────────────────────────────────────────────────────────────
echo ""
echo "── [3/3] Building dashboard…"
cd "$SHRIKE_ROOT/dashboard"
npm install --silent
npm run build
echo "    ✅ Dashboard: dashboard/dist/"

echo ""
echo "✅ All builds complete."

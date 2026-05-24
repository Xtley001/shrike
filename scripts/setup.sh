#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# SHRIKE — Initial Setup Script
# Run once on a fresh deployment server.
# ─────────────────────────────────────────────────────────────────────────────
set -euo pipefail

SHRIKE_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SECRETS_DIR="/secrets/shrike"

echo "==> SHRIKE Setup"
echo "    Root: $SHRIKE_ROOT"

# ── 1. Create shrike system user ──────────────────────────────────────────────
if ! id shrike &>/dev/null; then
    echo "==> Creating system user 'shrike'"
    sudo useradd --system --no-create-home --shell /usr/sbin/nologin shrike
fi

# ── 2. Create secrets directory ───────────────────────────────────────────────
sudo mkdir -p "$SECRETS_DIR"
sudo chown shrike:shrike "$SECRETS_DIR"
sudo chmod 700 "$SECRETS_DIR"
echo "==> Secrets directory: $SECRETS_DIR"

# ── 3. Generate API token ─────────────────────────────────────────────────────
if [[ ! -f "$SECRETS_DIR/api_token" ]]; then
    TOKEN=$(openssl rand -hex 32)
    echo "$TOKEN" | sudo tee "$SECRETS_DIR/api_token" > /dev/null
    sudo chmod 400 "$SECRETS_DIR/api_token"
    echo "==> API token generated: $SECRETS_DIR/api_token"
    echo "    Add SHRIKE_API_TOKEN=$TOKEN to .env.local"
    echo "    Add VITE_API_TOKEN=$TOKEN to dashboard/.env.local"
else
    echo "==> API token already exists"
fi

# ── 4. Create executor keystore ───────────────────────────────────────────────
echo ""
echo "==> Executor Keystore Setup"
echo "    NOTE: Only deposit GAS to the executor wallet."
echo "    Profit is swept to PROFIT_WALLET automatically."
echo ""

if [[ ! -f "$SECRETS_DIR/executor.json" ]]; then
    echo "    To create a keystore, run:"
    echo "    cast wallet new --keystore-dir $SECRETS_DIR --keystore-name executor"
    echo "    Then set EXECUTOR_KEYSTORE_PATH=$SECRETS_DIR/executor.json"
else
    echo "==> Executor keystore already exists"
fi

# ── 5. Copy .env.example if .env.local missing ───────────────────────────────
if [[ ! -f "$SHRIKE_ROOT/.env.local" ]]; then
    cp "$SHRIKE_ROOT/.env.example" "$SHRIKE_ROOT/.env.local"
    echo "==> Copied .env.example → .env.local — fill in all addresses"
fi

if [[ ! -f "$SHRIKE_ROOT/dashboard/.env.local" ]]; then
    cp "$SHRIKE_ROOT/dashboard/.env.example" "$SHRIKE_ROOT/dashboard/.env.local"
    echo "==> Copied dashboard/.env.example → dashboard/.env.local"
fi

# ── 6. Install systemd service ────────────────────────────────────────────────
if [[ -d /etc/systemd/system ]]; then
    sudo cp "$SHRIKE_ROOT/infra/systemd/shrike-bot.service" /etc/systemd/system/
    sudo systemctl daemon-reload
    echo "==> systemd service installed"
    echo "    Start with: sudo systemctl start shrike-bot"
    echo "    Enable on boot: sudo systemctl enable shrike-bot"
fi

# ── 7. Install Nginx config ───────────────────────────────────────────────────
if [[ -d /etc/nginx/sites-available ]]; then
    sudo cp "$SHRIKE_ROOT/infra/nginx/shrike.conf" /etc/nginx/sites-available/shrike
    sudo ln -sf /etc/nginx/sites-available/shrike /etc/nginx/sites-enabled/shrike 2>/dev/null || true
    sudo nginx -t && echo "==> Nginx config installed and valid"
fi

echo ""
echo "✅ Setup complete. Next steps:"
echo "   1. Fill in all addresses in .env.local"
echo "   2. Deploy the contract: cd contracts && forge script script/Deploy.s.sol --broadcast"
echo "   3. Build the bot: cd bot && cargo build --release"
echo "   4. Build the dashboard: cd dashboard && npm install && npm run build"
echo "   5. Start: sudo systemctl start shrike-bot"

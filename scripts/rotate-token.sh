#!/usr/bin/env bash
# rotate-token.sh — Rotate the SHRIKE_API_TOKEN secret in-place.
# Required by Build Instructor §3.4 and security rule §33.
# Usage: sudo bash scripts/rotate-token.sh
set -euo pipefail

ENV_FILE="/opt/shrike/.env.local"
NEW_TOKEN=$(openssl rand -hex 32)
sed -i "s/^SHRIKE_API_TOKEN=.*/SHRIKE_API_TOKEN=${NEW_TOKEN}/" "${ENV_FILE}"
echo "Token rotated. Restart shrike-bot.service to apply: sudo systemctl restart shrike-bot"

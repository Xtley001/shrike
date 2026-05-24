#!/usr/bin/env bash
# backup-wallet.sh — Back up the encrypted executor keystore to a safe location.
# Required by Build Instructor §2.1.
# Usage: sudo bash scripts/backup-wallet.sh /path/to/backup/destination
set -euo pipefail

KEYSTORE_PATH="${EXECUTOR_KEYSTORE_PATH:-/opt/shrike/secrets/executor.json}"
BACKUP_DIR="${1:-/opt/shrike/backups}"
TIMESTAMP=$(date +%Y%m%d-%H%M%S)
BACKUP_FILE="${BACKUP_DIR}/executor-${TIMESTAMP}.json.enc"

mkdir -p "${BACKUP_DIR}"
chmod 700 "${BACKUP_DIR}"

# The keystore is already encrypted — copy it directly.
cp "${KEYSTORE_PATH}" "${BACKUP_FILE}"
chmod 600 "${BACKUP_FILE}"
echo "Keystore backed up to ${BACKUP_FILE}"
echo "IMPORTANT: Store this backup in a separate physical location from the running server."

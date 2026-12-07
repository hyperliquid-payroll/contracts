#!/usr/bin/env bash
# Builds and deploys payroll_vault and treasury_pool to a Soroban network,
# then prints the two contract IDs the backend/frontend .env files need.
#
# Usage: scripts/deploy.sh <network> <source-identity>
# Example: scripts/deploy.sh testnet alice
set -euo pipefail

NETWORK="${1:?usage: deploy.sh <network> <source-identity>}"
SOURCE="${2:?usage: deploy.sh <network> <source-identity>}"

cd "$(dirname "$0")/.."

echo "==> Building wasm (release)"
cargo build --target wasm32-unknown-unknown --release

VAULT_WASM="target/wasm32-unknown-unknown/release/payroll_vault.wasm"
POOL_WASM="target/wasm32-unknown-unknown/release/treasury_pool.wasm"

echo "==> Deploying treasury_pool to $NETWORK"
POOL_ID=$(soroban contract deploy \
  --wasm "$POOL_WASM" \
  --network "$NETWORK" \
  --source "$SOURCE")
echo "treasury_pool: $POOL_ID"

echo "==> Deploying payroll_vault to $NETWORK"
VAULT_ID=$(soroban contract deploy \
  --wasm "$VAULT_WASM" \
  --network "$NETWORK" \
  --source "$SOURCE")
echo "payroll_vault: $VAULT_ID"

cat <<EOF

Deployed. Next steps:
  1. Initialize treasury_pool: soroban contract invoke --id $POOL_ID \\
       --network $NETWORK --source $SOURCE -- initialize \\
       --admin <admin-address> --token <usdc-token-id> --apr_bps <bps>
  2. Initialize payroll_vault: soroban contract invoke --id $VAULT_ID \\
       --network $NETWORK --source $SOURCE -- initialize \\
       --admin <admin-address> --token <usdc-token-id>
  3. Wire them together: soroban contract invoke --id $VAULT_ID \\
       --network $NETWORK --source $SOURCE -- set_yield_pool --pool $POOL_ID

Set these in backend/.env and frontend/.env.local:
  VAULT_CONTRACT_ID=$VAULT_ID
  NEXT_PUBLIC_PAYROLL_VAULT_CONTRACT_ID=$VAULT_ID
EOF

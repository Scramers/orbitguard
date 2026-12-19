#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

export RUSTUP_HOME="/workspace/sj3-stellar-hack/.rustup"
export CARGO_HOME="/workspace/sj3-stellar-hack/.cargo"
export PATH="/workspace/sj3-stellar-hack/.cargo/bin:/workspace/sj3-stellar-hack/bin:$PATH"

REFLECTOR_CEX="CCYOZJCOPG34LLQQ7N24YXBM7LL62R7ONMZ3G6WZAAYPB5OYKOMJRN63"
REDSTONE_BTC="CA4ANRUJLWRNEY6JT46LP2O7YM2R7HJWYWWIQUPW3WQEYXTV7GHIPC3L"
REDSTONE_ETH="CBCT7A5D5SBYUNXYD223N7ODZGENYJPEK32XNVWM3DJ4YFIWQGZUHWIM"

extract_tx() {
  echo "$1" | grep -oE 'https://stellar.expert/explorer/testnet/tx/[0-9a-f]+' | tail -1 || true
}

echo "=== 1. Generating & funding testnet accounts ==="
if ! stellar keys address orbitguard-admin >/dev/null 2>&1; then
  stellar keys generate orbitguard-admin --network testnet --fund
fi
if ! stellar keys address orbitguard-recipient >/dev/null 2>&1; then
  stellar keys generate orbitguard-recipient --network testnet --fund
fi
ADMIN_ADDR="$(stellar keys address orbitguard-admin)"
RECIPIENT_ADDR="$(stellar keys address orbitguard-recipient)"
echo "ADMIN_ADDR=$ADMIN_ADDR"
echo "RECIPIENT_ADDR=$RECIPIENT_ADDR"

echo "=== 2. Building WASM contracts ==="
stellar contract build >/dev/null

echo "=== 3. Deploying orbit_guard & guarded_treasury ==="
OG_DEPLOY_OUT="$(stellar contract deploy --wasm target/wasm32v1-none/release/orbit_guard.wasm --source orbitguard-admin --network testnet 2>&1)"
echo "$OG_DEPLOY_OUT"
OG_ID="$(echo "$OG_DEPLOY_OUT" | grep -oE '^C[A-Z0-9]{55}$' | tail -1)"
OG_DEPLOY_TX="$(extract_tx "$OG_DEPLOY_OUT")"

GT_DEPLOY_OUT="$(stellar contract deploy --wasm target/wasm32v1-none/release/guarded_treasury.wasm --source orbitguard-admin --network testnet 2>&1)"
echo "$GT_DEPLOY_OUT"
GT_ID="$(echo "$GT_DEPLOY_OUT" | grep -oE '^C[A-Z0-9]{55}$' | tail -1)"
GT_DEPLOY_TX="$(extract_tx "$GT_DEPLOY_OUT")"

echo "OG_ID=$OG_ID"
echo "GT_ID=$GT_ID"

echo "=== 4. Initializing contracts ==="
OG_INIT_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- init --admin "$ADMIN_ADDR" 2>&1)"
OG_INIT_TX="$(extract_tx "$OG_INIT_OUT")"
echo "OG_INIT_TX=$OG_INIT_TX"

GT_INIT_OUT="$(stellar contract invoke --id "$GT_ID" --source orbitguard-admin --network testnet --send=yes -- init --admin "$ADMIN_ADDR" --guard "$OG_ID" --max_single_usd_e8 10000000000000 2>&1)"
GT_INIT_TX="$(extract_tx "$GT_INIT_OUT")"
echo "GT_INIT_TX=$GT_INIT_TX"

echo "=== 5. Configuring BTC, ETH, XLM assets & live oracles ==="
# BTC: min_quorum=2, max_staleness=86400s (24h heartbeat safety for RedStone testnet), max_dev=500 bps (5%), $1k-$500k
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- configure_asset   --asset BTC --min_quorum 2 --max_staleness_secs 86400 --max_deviation_bps 500 --min_price 100000000000 --max_price 50000000000000 >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset BTC --feed_id reflector --kind '"Reflector"' --feed_address "$REFLECTOR_CEX" --label Reflector >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset BTC --feed_id redstone --kind '"RedStone"' --feed_address "$REDSTONE_BTC" --label RedStone >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset BTC --feed_id sentinel --kind '"Push"' --label Sentinel >/dev/null

# ETH: live Reflector + live RedStone
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- configure_asset   --asset ETH --min_quorum 2 --max_staleness_secs 86400 --max_deviation_bps 500 --min_price 10000000000 --max_price 5000000000000 >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset ETH --feed_id reflector --kind '"Reflector"' --feed_address "$REFLECTOR_CEX" --label Reflector >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset ETH --feed_id redstone --kind '"RedStone"' --feed_address "$REDSTONE_ETH" --label RedStone >/dev/null

# XLM: live Reflector + Sentinel push
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- configure_asset   --asset XLM --min_quorum 2 --max_staleness_secs 86400 --max_deviation_bps 500 --min_price 1000000 --max_price 10000000000 >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset XLM --feed_id reflector --kind '"Reflector"' --feed_address "$REFLECTOR_CEX" --label Reflector >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset XLM --feed_id sentinel --kind '"Push"' --label Sentinel >/dev/null

NOW_TS="$(date +%s)"
# Push healthy sentinel prices matching live Reflector/RedStone
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- push_feed_price   --feed_id sentinel --asset BTC --price 4693000000000 --timestamp "$NOW_TS" >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- push_feed_price   --feed_id sentinel --asset XLM --price 12130000 --timestamp "$NOW_TS" >/dev/null

echo "=== 6. Funding GuardedTreasury vault (2.0 BTC) ==="
DEPOSIT_OUT="$(stellar contract invoke --id "$GT_ID" --source orbitguard-admin --network testnet --send=yes -- deposit_vault --asset BTC --amount_e8 200000000 2>&1)"
DEPOSIT_TX="$(extract_tx "$DEPOSIT_OUT")"
echo "DEPOSIT_TX=$DEPOSIT_TX"

echo "=== 7. Scenario A: Healthy multi-oracle verification & GuardedTreasury execution ==="
HEALTHY_CHECK_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- check_and_record --asset BTC 2>&1)"
echo "$HEALTHY_CHECK_OUT"
HEALTHY_CHECK_TX="$(extract_tx "$HEALTHY_CHECK_OUT")"

TRANSFER_OK_OUT="$(stellar contract invoke --id "$GT_ID" --source orbitguard-admin --network testnet --send=yes -- execute_guarded_transfer --asset BTC --amount_e8 25000000 --recipient "$RECIPIENT_ADDR" 2>&1)"
echo "$TRANSFER_OK_OUT"
TRANSFER_OK_TX="$(extract_tx "$TRANSFER_OK_OUT")"

echo "=== 8. Scenario B: Rogue oracle manipulation (+30% spike) -> Circuit Breaker Trip + Treasury Block ==="
ATTACK_PUSH_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- push_feed_price --feed_id sentinel --asset BTC --price 6200000000000 --timestamp "$NOW_TS" 2>&1)"
ATTACK_PUSH_TX="$(extract_tx "$ATTACK_PUSH_OUT")"

TRIP_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- check_and_record --asset BTC 2>&1)"
echo "$TRIP_OUT"
TRIP_TX="$(extract_tx "$TRIP_OUT")"

echo "--- Attempting guarded transfer during oracle attack (MUST BLOCK) ---"
set +e
BLOCKED_OUT="$(stellar contract invoke --id "$GT_ID" --source orbitguard-admin --network testnet --send=yes -- execute_guarded_transfer --asset BTC --amount_e8 25000000 --recipient "$RECIPIENT_ADDR" 2>&1)"
BLOCKED_RC=$?
set -e
echo "BLOCKED_RC=$BLOCKED_RC"
echo "$BLOCKED_OUT" | tail -8

echo "=== 9. Scenario C: Disable rogue feed -> Pure live Reflector + RedStone recovery ==="
RECOVER_DISABLE_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- set_feed_enabled --asset BTC --feed_id sentinel --enabled false 2>&1)"
RECOVER_CHECK_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- check_and_record --asset BTC 2>&1)"
echo "$RECOVER_CHECK_OUT"
RECOVER_CHECK_TX="$(extract_tx "$RECOVER_CHECK_OUT")"

ETH_CHECK_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- check_and_record --asset ETH 2>&1)"
ETH_CHECK_TX="$(extract_tx "$ETH_CHECK_OUT")"

cat > "$ROOT_DIR/deployments.testnet.json" <<JSON
{
  "network": "testnet",
  "networkPassphrase": "Test SDF Network ; September 2015",
  "rpcUrl": "https://soroban-testnet.stellar.org",
  "deployedAtUtc": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "accounts": {
    "admin": "$ADMIN_ADDR",
    "recipient": "$RECIPIENT_ADDR"
  },
  "contracts": {
    "orbitGuard": "$OG_ID",
    "guardedTreasury": "$GT_ID"
  },
  "externalOracles": {
    "reflectorCexDex": "$REFLECTOR_CEX",
    "redstoneBtcUsd": "$REDSTONE_BTC",
    "redstoneEthUsd": "$REDSTONE_ETH"
  },
  "transactions": {
    "orbitGuardDeploy": "$OG_DEPLOY_TX",
    "guardedTreasuryDeploy": "$GT_DEPLOY_TX",
    "orbitGuardInit": "$OG_INIT_TX",
    "guardedTreasuryInit": "$GT_INIT_TX",
    "vaultDeposit": "$DEPOSIT_TX",
    "healthyMultiOracleCheckBtc": "$HEALTHY_CHECK_TX",
    "guardedTreasuryTransferSuccess": "$TRANSFER_OK_TX",
    "rogueOracleAttackPush": "$ATTACK_PUSH_TX",
    "circuitBreakerTrippedEvent": "$TRIP_TX",
    "recoveryPureLiveCheckBtc": "$RECOVER_CHECK_TX",
    "liveMultiOracleCheckEth": "$ETH_CHECK_TX"
  },
  "blockedTransferVerification": {
    "exitCode": $BLOCKED_RC,
    "expectedError": "Error(Contract, #5) GuardBlocked"
  }
}
JSON

echo "=== DONE! deployments.testnet.json ==="
cat "$ROOT_DIR/deployments.testnet.json"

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

ADMIN_ADDR="$(stellar keys address orbitguard-admin)"
RECIPIENT_ADDR="$(stellar keys address orbitguard-recipient)"
OG_ID="${OG_ID:-CCO72KV5MLQZR54HLKWA5GNB2EWSYNFW4TCYG7FPZJPHUMEQM225LFEU}"
GT_ID="${GT_ID:-CAAEKQXCAFG2QUA2NX5ZXAIRQ2PQVQG2E4OO23XUECBNI5HIQM4TQH7X}"

OG_DEPLOY_TX="https://stellar.expert/explorer/testnet/tx/82eb0665ccd0b775fa92b6489e0a82c925d09d84e498ce5facae06ba952187ee"
GT_DEPLOY_TX="https://stellar.expert/explorer/testnet/tx/498e6a95817e7a7787bd18575df3ed9f362db72393c30d319741ae7d691426bb"
OG_INIT_TX="https://stellar.expert/explorer/testnet/tx/6469ee79b9abd313605634c9cf13b8af4d6329fc9ed97b60b801bd02f3943a9b"
GT_INIT_TX="https://stellar.expert/explorer/testnet/tx/8460dd84f20b2a0068979faa34b62c5f1593cf39f4aa6f616ddb7854cd9a89bd"

echo "=== 5. Registering live Reflector + RedStone + Sentinel feeds for BTC, ETH, XLM ==="
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset BTC --feed_id reflector --kind '"Reflector"' --feed_address "\"$REFLECTOR_CEX\"" --label Reflector >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset BTC --feed_id redstone --kind '"RedStone"' --feed_address "\"$REDSTONE_BTC\"" --label RedStone >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset BTC --feed_id sentinel --kind '"Push"' --label Sentinel >/dev/null

stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- configure_asset   --asset ETH --min_quorum 2 --max_staleness_secs 86400 --max_deviation_bps 500 --min_price 10000000000 --max_price 5000000000000 >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset ETH --feed_id reflector --kind '"Reflector"' --feed_address "\"$REFLECTOR_CEX\"" --label Reflector >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset ETH --feed_id redstone --kind '"RedStone"' --feed_address "\"$REDSTONE_ETH\"" --label RedStone >/dev/null

stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- configure_asset   --asset XLM --min_quorum 2 --max_staleness_secs 86400 --max_deviation_bps 500 --min_price 1000000 --max_price 10000000000 >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset XLM --feed_id reflector --kind '"Reflector"' --feed_address "\"$REFLECTOR_CEX\"" --label Reflector >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- register_feed   --asset XLM --feed_id sentinel --kind '"Push"' --label Sentinel >/dev/null

NOW_TS="$(date +%s)"
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- push_feed_price   --feed_id sentinel --asset BTC --price 4693000000000 --timestamp "$NOW_TS" >/dev/null
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- push_feed_price   --feed_id sentinel --asset XLM --price 12130000 --timestamp "$NOW_TS" >/dev/null

echo "=== 6. Funding GuardedTreasury vault (2.0 BTC) ==="
DEPOSIT_OUT="$(stellar contract invoke --id "$GT_ID" --source orbitguard-admin --network testnet --send=yes -- deposit_vault --asset BTC --amount_e8 200000000 2>&1)"
DEPOSIT_TX="$(extract_tx "$DEPOSIT_OUT")"
echo "DEPOSIT_TX=$DEPOSIT_TX"

echo "=== 7. Scenario A: Healthy multi-oracle verification & GuardedTreasury execution ==="
HEALTHY_CHECK_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- check_and_record --asset BTC 2>&1)"
echo "$HEALTHY_CHECK_OUT" | tail -6
HEALTHY_CHECK_TX="$(extract_tx "$HEALTHY_CHECK_OUT")"

TRANSFER_OK_OUT="$(stellar contract invoke --id "$GT_ID" --source orbitguard-admin --network testnet --send=yes -- execute_guarded_transfer --asset BTC --amount_e8 25000000 --recipient "$RECIPIENT_ADDR" 2>&1)"
echo "$TRANSFER_OK_OUT" | tail -6
TRANSFER_OK_TX="$(extract_tx "$TRANSFER_OK_OUT")"

echo "=== 8. Scenario B: Rogue oracle manipulation (+30% spike) -> Circuit Breaker Trip + Treasury Block ==="
ATTACK_PUSH_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- push_feed_price --feed_id sentinel --asset BTC --price 6200000000000 --timestamp "$NOW_TS" 2>&1)"
ATTACK_PUSH_TX="$(extract_tx "$ATTACK_PUSH_OUT")"

TRIP_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- check_and_record --asset BTC 2>&1)"
echo "$TRIP_OUT" | tail -6
TRIP_TX="$(extract_tx "$TRIP_OUT")"

echo "--- Attempting guarded transfer during oracle attack (MUST BLOCK) ---"
set +e
BLOCKED_OUT="$(stellar contract invoke --id "$GT_ID" --source orbitguard-admin --network testnet --send=yes -- execute_guarded_transfer --asset BTC --amount_e8 25000000 --recipient "$RECIPIENT_ADDR" 2>&1)"
BLOCKED_RC=$?
set -e
echo "BLOCKED_RC=$BLOCKED_RC"
echo "$BLOCKED_OUT" | tail -6

echo "=== 9. Scenario C: Disable rogue feed -> Pure live Reflector + RedStone recovery ==="
stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- set_feed_enabled --asset BTC --feed_id sentinel --enabled false >/dev/null
RECOVER_CHECK_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- check_and_record --asset BTC 2>&1)"
echo "$RECOVER_CHECK_OUT" | tail -6
RECOVER_CHECK_TX="$(extract_tx "$RECOVER_CHECK_OUT")"

ETH_CHECK_OUT="$(stellar contract invoke --id "$OG_ID" --source orbitguard-admin --network testnet --send=yes -- check_and_record --asset ETH 2>&1)"
echo "$ETH_CHECK_OUT" | tail -6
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

cat "$ROOT_DIR/deployments.testnet.json"

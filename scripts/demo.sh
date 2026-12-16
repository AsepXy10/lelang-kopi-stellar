#!/usr/bin/env bash
# Lelang Kopi Temanggung — full Stellar testnet demo.
#
# Generates fresh testnet-only accounts (stored in ./.env, chmod 600),
# funds them from friendbot, deploys the contract with native XLM (SAC)
# as the escrow token, then runs the 3-lot auction end-to-end:
#   LOT-1 settled, LOT-2 closed with no winner, LOT-3 refunded.
# Every transaction hash is printed. Testnet only — no real funds.
#
# Prerequisites: stellar CLI on PATH (or set STELLAR=/path/to/stellar),
# Rust + wasm32v1-none target for the contract build.
set -euo pipefail
cd "$(dirname "$0")/.."

STELLAR="${STELLAR:-stellar}"
NETWORK="testnet"
RPC_URL="${RPC_URL:-https://soroban-testnet.stellar.org}"
XLM=10000000
LOG="demo-output.log"
: > "$LOG"

say() { echo "$@" | tee -a "$LOG"; }

# --- identities -------------------------------------------------------------
if [ ! -f .env ]; then
  say "== Generating fresh testnet-only identities =="
  TMP_CFG="$(mktemp -d)"
  {
    for name in seller rina agus dewi budi; do
      "$STELLAR" keys generate "$name" --config-dir "$TMP_CFG" >/dev/null 2>&1
      secret="$("$STELLAR" keys show "$name" --config-dir "$TMP_CFG")"
      pub="$("$STELLAR" keys public-key "$name" --config-dir "$TMP_CFG")"
      upper="$(echo "$name" | tr '[:lower:]' '[:upper:]')"
      echo "${upper}_SECRET=$secret"
      echo "${upper}_PUBLIC=$pub"
    done
  } > .env
  chmod 600 .env
  rm -rf "$TMP_CFG"
fi
# shellcheck disable=SC1091
source .env

for name in seller rina agus dewi budi; do
  upper="$(echo "$name" | tr '[:lower:]' '[:upper:]')"
  pub_var="${upper}_PUBLIC"
  say "Funding $name (${!pub_var}) via friendbot..."
  curl -s --max-time 60 "https://friendbot.stellar.org/?addr=${!pub_var}" >/dev/null || true
done
sleep 5

# --- build + deploy ---------------------------------------------------------
WASM="target/wasm32v1-none/release/lelang_kopi.wasm"
if [ ! -f "$WASM" ]; then
  say "== Building contract =="
  "$STELLAR" contract build 2>&1 | tee -a "$LOG"
fi

TOKEN_ID="$("$STELLAR" contract id asset --asset native --rpc-url "$RPC_URL" --network-passphrase "Test SDF Network ; September 2015")"
say "Native XLM SAC: $TOKEN_ID"

say "== Deploying contract =="
CONTRACT_ID="$(STELLAR_ACCOUNT="$SELLER_SECRET" "$STELLAR" contract deploy \
  --wasm "$WASM" --rpc-url "$RPC_URL" --network-passphrase "Test SDF Network ; September 2015" -- --token "$TOKEN_ID" 2>>"$LOG")"
say "Contract ID: $CONTRACT_ID"
echo "CONTRACT_ID=$CONTRACT_ID" >> .env

invoke() { # invoke <secret> <label> <fn> [args...]
  local secret="$1" label="$2"; shift 2
  say "-- $label"
  STELLAR_ACCOUNT="$secret" "$STELLAR" contract invoke \
    --id "$CONTRACT_ID" --rpc-url "$RPC_URL" --network-passphrase "Test SDF Network ; September 2015" --send=yes -- "$@" 2>&1 | tee -a "$LOG"
}

# Windows are seconds for the demo (production lots would use days).
DURATION=90; ANTI_SNIPE=20; SHIP_WIN=90; RECEIPT_WIN=90

create_lot() { # create_lot <village> <altitude> <varietal> <process> <weight_g> <cupping> <reserve_xlm>
  invoke "$SELLER_SECRET" "create_lot $1 (reserve $7 XLM)" create_lot \
    --seller "$SELLER_PUBLIC" --village "$1" --altitude_m "$2" \
    --varietal "$3" --process "$4" --weight_grams "$5" --cupping_score "$6" \
    --harvest_year 2026 --reserve "$(($7 * XLM))" \
    --duration_secs $DURATION --anti_snipe_secs $ANTI_SNIPE \
    --ship_window_secs $SHIP_WIN --receipt_window_secs $RECEIPT_WIN
}

say "== Creating 3 lots =="
create_lot Kledung   1400 arabika natural 10000 86 2
create_lot Wonokerso 1200 arabika washed  25000 84 3
create_lot Ngadirejo  900 robusta honey   50000 80 1

say "== Bidding war on LOT-1 (2 -> 4 XLM); LOT-3 single bid; LOT-2 none =="
invoke "$RINA_SECRET" "rina bids 2 XLM on LOT-1"   bid --bidder "$RINA_PUBLIC" --lot_id 1 --amount $((2 * XLM))
invoke "$AGUS_SECRET" "agus bids 2.5 XLM on LOT-1" bid --bidder "$AGUS_PUBLIC" --lot_id 1 --amount $((25 * XLM / 10))
invoke "$DEWI_SECRET" "dewi bids 3 XLM on LOT-1"   bid --bidder "$DEWI_PUBLIC" --lot_id 1 --amount $((3 * XLM))
invoke "$BUDI_SECRET" "budi bids 3.5 XLM on LOT-1" bid --bidder "$BUDI_PUBLIC" --lot_id 1 --amount $((35 * XLM / 10))
invoke "$RINA_SECRET" "rina bids 4 XLM on LOT-1"   bid --bidder "$RINA_PUBLIC" --lot_id 1 --amount $((4 * XLM))
invoke "$AGUS_SECRET" "agus bids 1 XLM on LOT-3"   bid --bidder "$AGUS_PUBLIC" --lot_id 3 --amount $((1 * XLM))

say "Waiting for bidding windows to end (${DURATION}s + margin)..."
sleep $((DURATION + 15))

say "== Closing all lots =="
invoke "$SELLER_SECRET" "close LOT-1" close_lot --lot_id 1
invoke "$SELLER_SECRET" "close LOT-2 (no winner)" close_lot --lot_id 2
invoke "$SELLER_SECRET" "close LOT-3" close_lot --lot_id 3

say "== LOT-1: ship -> confirm -> seller paid; outbid refunds claimed =="
invoke "$SELLER_SECRET" "mark LOT-1 shipped" mark_shipped \
  --seller "$SELLER_PUBLIC" --lot_id 1 --tracking_note "JNE REG JT1234567890"
invoke "$RINA_SECRET" "rina confirms receipt LOT-1" confirm_receipt \
  --buyer "$RINA_PUBLIC" --lot_id 1
invoke "$SELLER_SECRET" "seller claims 4 XLM proceeds" claim --address "$SELLER_PUBLIC"
invoke "$AGUS_SECRET" "agus claims outbid refund 2.5" claim --address "$AGUS_PUBLIC"
invoke "$DEWI_SECRET" "dewi claims outbid refund 3" claim --address "$DEWI_PUBLIC"
invoke "$BUDI_SECRET" "budi claims outbid refund 3.5" claim --address "$BUDI_PUBLIC"
invoke "$RINA_SECRET" "rina claims outbid refund 2" claim --address "$RINA_PUBLIC"

say "Waiting past LOT-3 ship deadline (${SHIP_WIN}s + margin)..."
sleep $((SHIP_WIN + 15))

say "== LOT-3: seller never shipped -> winner refunded in full =="
invoke "$AGUS_SECRET" "claim_refund LOT-3" claim_refund --lot_id 3
invoke "$AGUS_SECRET" "agus claims 1 XLM refund" claim --address "$AGUS_PUBLIC"

say "== Final lot states =="
for id in 1 2 3; do
  STELLAR_ACCOUNT="$SELLER_SECRET" "$STELLAR" contract invoke \
    --id "$CONTRACT_ID" --rpc-url "$RPC_URL" --network-passphrase "Test SDF Network ; September 2015" --send=no -- get_lot --lot_id "$id" 2>&1 | tee -a "$LOG"
done

say "Demo done. Contract: $CONTRACT_ID"
say "Verify on https://stellar.expert/explorer/testnet/contract/$CONTRACT_ID"

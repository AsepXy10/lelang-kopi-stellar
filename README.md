# Lelang Kopi Temanggung on Stellar

**A coffee-lot auction on Stellar where the bid stays locked until the beans arrive.**

Temanggung, Central Java grows excellent arabica and robusta, but a
smallholder selling a coffee lot online today has two bad options: ship
first and risk never being paid, or demand payment upfront and ask the
buyer to trust a stranger. Lelang Kopi Temanggung removes that trust
problem with a two-stage escrow auction written as a Soroban smart
contract, settled in XLM (or any Stellar Asset Contract token, e.g. a
stablecoin) on Stellar's payment rails.

Built fresh for **Stellar Hacks: Full Orbit** (DoraHacks, Dec 2026).

## How it works

1. **List** — a seller lists a structured coffee lot: village, altitude,
   varietal, process, weight, cupping score, harvest year — plus a reserve
   price and a bidding window. Lots are structured data, not free text.
2. **Bid** — every bid is escrowed in the contract immediately. Outbid
   bidders pull their refund in full at any time (`claim`). A bid landing
   inside the anti-snipe window extends the auction so others can answer.
3. **Close** — after the end time anyone can close the lot. No bids: it
   closes with no winner. With bids, the winner's payment stays locked.
4. **Ship** — the seller marks the lot shipped with a courier tracking
   note recorded on-chain, before the ship deadline.
5. **Confirm** — the buyer confirms receipt, and only then does the
   payment become claimable by the seller.
6. **Timeouts protect both sides** — seller never ships: the winner is
   refunded in full after the ship deadline. Buyer never confirms: the
   seller is paid in full after the receipt deadline.

No protocol fee, no admin, and nobody can cancel a lot once a bid stands.
The contract balance always equals locked winning bids + claimable
balances (checked in the test suite).

## Live on Stellar testnet

- Contract ID: `CCCGUY32IOO3NDHTM3AWGWNQQ27EGIGJM3EDOEUJINYAWKG64T26YK4T`
- Escrow token: native XLM via its Stellar Asset Contract
- Demo transactions: see [BUILD-LOG.md](BUILD-LOG.md) — three lots
  proving all three paths: **settled**, **closed with no winner**, and
  **refunded** (seller never shipped).

## How to run

Prerequisites: Rust (stable) with the `wasm32v1-none` target, and the
[Stellar CLI](https://developers.stellar.org/docs/tools/cli).

```bash
rustup target add wasm32v1-none

# Unit tests (10 tests: happy path, no-winner, never-ship refund,
# never-confirm payout, anti-snipe, bid validation, access control,
# escrow conservation across three lots)
cargo test

# Build the contract wasm
stellar contract build

# Full testnet demo: generates + friendbot-funds 5 testnet accounts,
# deploys the contract, runs the 3-lot auction end-to-end and prints
# every transaction hash. Testnet only — no real funds.
bash scripts/demo.sh
# (or: pip install stellar-sdk && python3 scripts/demo.py)
```

The demo script is self-contained: it creates fresh testnet-only
identities (seller, rina, agus, dewi, budi), funds them from friendbot,
deploys with the native XLM SAC as the escrow token, then runs:

- **LOT-1** Arabika Kledung Natural 10 kg — 5-bid war (2 → 4 XLM),
  ship with tracking note, buyer confirms, seller claims 4 XLM,
  outbid refunds claimed.
- **LOT-2** Arabika Wonokerso Washed 25 kg — no bids, closes no-winner.
- **LOT-3** Robusta Ngadirejo Honey 50 kg — winner at 1 XLM, seller
  never ships, full refund after the ship deadline.

Bidding/ship/receipt windows are shortened to seconds for the demo;
production lots would use days — same code path, different numbers.

## Contract interface

| Function | Who | What |
|---|---|---|
| `create_lot(seller, village, altitude_m, varietal, process, weight_grams, cupping_score, harvest_year, reserve, duration_secs, anti_snipe_secs, ship_window_secs, receipt_window_secs)` | seller | List a lot, returns lot id |
| `bid(bidder, lot_id, amount)` | anyone | Escrow a bid; previous bidder becomes refundable |
| `close_lot(lot_id)` | anyone | Close after end time |
| `mark_shipped(seller, lot_id, tracking_note)` | seller | Record shipment + tracking note |
| `confirm_receipt(buyer, lot_id)` | winner | Release payment to seller |
| `claim_refund(lot_id)` | anyone | After ship deadline: refund winner in full |
| `claim_seller_payment(lot_id)` | anyone | After receipt deadline: pay seller in full |
| `claim(address)` | anyone | Pull all claimable funds |
| `get_lot(lot_id)` / `lot_count()` / `claimable_of(address)` / `token()` | — | Views |

Amounts are in the escrow token's smallest unit (stroops for XLM).
Times are ledger timestamps in seconds.

## Layout

```
contracts/lelang-kopi/src/lib.rs    the Soroban contract
contracts/lelang-kopi/src/test.rs   unit tests
scripts/demo.sh                     one-command testnet demo
BUILD-LOG.md                        dated evidence log (contract ID, tx hashes)
DEMO-VIDEO-SCRIPT.md                demo video outline
```

## Why Stellar

Coffee lots are real-world assets traded across distance: a roastery in
Jakarta buying from a farmer in Temanggung needs payment finality in
seconds, fees that don't eat a small lot's margin, and an escrow both
sides can verify. Stellar gives that today — XLM or stablecoin
settlement, Soroban escrow logic, and a public ledger either side can
audit. This contract is the auction + escrow layer; the same pattern
fits any physical-goods lot trade where delivery takes days.

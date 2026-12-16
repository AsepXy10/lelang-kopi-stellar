# Build log — Lelang Kopi Temanggung on Stellar

Built fresh during Stellar Hacks: Full Orbit (submissions open 14 Dec 2026,
close 29 Dec 2026 20:00 UTC). No code copied from any earlier project;
only the coffee-escrow concept carried over, reimplemented from scratch
as a Soroban contract.

## 15 Dec 2026

- Rules verified from the DoraHacks hackathon page (mirrors): public
  repo + README, something running on Stellar (testnet OK, contract IDs /
  tx hashes for verification), clear run instructions, demo video
  optional. Judging: working product 30, innovation 25, market fit 25,
  code quality 20; only work done during the hackathon is scored.
- Toolchain installed under `toolchain/` (workspace-local): Rust stable
  1.100.1 + `wasm32v1-none` target, Stellar CLI 30.0.1, soroban-sdk 30.0.0.
- Contract written: `contracts/lelang-kopi/src/lib.rs` — structured
  coffee lots, escrowed bids, immediate outbid refunds, anti-snipe
  extension, two-stage settlement (ship with tracking note → buyer
  confirm → seller paid), never-ship full refund, never-confirm seller
  payout, pull-based `claim`, no fee, no admin.
- **Unit tests: 10/10 green** (`cargo test`) — happy path, no-winner,
  never-ship refund, never-confirm payout, anti-snipe, bid validation,
  close-too-early, access control (only seller ships / only winner
  confirms), claim edge cases, escrow conservation across three lots.
- Wasm built with `stellar contract build` (11,655 bytes).
  Wasm hash: `a442fff54cdc95d12123870921134748ee938cc5d2fc0bce2afe4c05278950c6`
- Note: on the build VM the stellar CLI could not reach any RPC endpoint
  (it ignores proxy environment variables and direct egress is blocked),
  so the deploy + demo below were driven with `scripts/demo.py`
  (Python stellar-sdk, which respects the proxy) against the public
  gateway RPC `https://soroban-rpc.testnet.stellar.gateway.fm`.
  `scripts/demo.sh` is the same flow via the stellar CLI for normal
  machines. Accounts are fresh testnet-only keypairs funded by
  friendbot; secrets live in `.env` (chmod 600, gitignored).

### Deployed to Stellar testnet

- Contract ID: `CCCGUY32IOO3NDHTM3AWGWNQQ27EGIGJM3EDOEUJINYAWKG64T26YK4T`
- Escrow token: native XLM SAC
  `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
- Upload wasm tx: `4ccd5301939dc6130f27064aee0ac2b1dacf89bd1b6534d612a9c7f754379ad1`
- Create contract tx: `4d2b51116cd8fe45072be4a4826de37f0d759c502530b0ebbc148dab7b2fb7ee`
- Explorer: https://stellar.expert/explorer/testnet/contract/CCCGUY32IOO3NDHTM3AWGWNQQ27EGIGJM3EDOEUJINYAWKG64T26YK4T

### 3-lot demo on testnet (all txs confirmed successful)

Windows shortened for the demo: bidding 90s, anti-snipe 20s,
ship/receipt 90s. Amounts in XLM.

| Step | Tx hash |
|---|---|
| create LOT-1 Kledung (reserve 2) | `3158bcbf22dc59018929259ac15ec19869e0a88c3001c5a27317b528bc023986` |
| create LOT-2 Wonokerso (reserve 3) | `8db0bd32b07be3a4f3174089d2c44815b21e691cbbaea6ed7f8dc96d9e7de7f3` |
| create LOT-3 Ngadirejo (reserve 1) | `c88beda0424f34ded1b3873edafc119358d7414db514ac6a8ce35a8015beba07` |
| rina bids 2 on LOT-1 | `170a7253ac506bec8b7fbf1e0f748bc6f92080340d3df517c2ba862f927e8e8b` |
| agus bids 2.5 on LOT-1 | `5a6c7e70ed6e380da95c27edc4d7a2b788b7429200b36e964f241444cd11f413` |
| dewi bids 3 on LOT-1 | `16dfc7ea32f9c46908bb71b35c00c200dc44d8daa26f600f69a318488b179a0d` |
| budi bids 3.5 on LOT-1 | `50a7e98f6c5d714bb5c630064228928a837eb58187b680ccd318da522c157652` |
| rina bids 4 on LOT-1 (wins) | `61d06072875cfaba5acac3819a4fdce93892081b6f4c0fec1680a82b23b339b5` |
| agus bids 1 on LOT-3 | `e88b5aa196d232d2fe977cb52e13c91a6da940a44199a602372a4682d9a64915` |
| close LOT-1 | `04f0b046ede6201d46d3a25a461bd4d5d15adf805c149f4d7f486ac8ef28041a` |
| close LOT-2 (no winner) | `daa00755158f332c03b803c99f437b776de1af872be9f49d3e74ed49b9780620` |
| close LOT-3 | `80ba0f2fbd72a385b13a6038190a5a3ba41243c41f6872f743b06203d157964b` |
| mark LOT-1 shipped (JNE REG JT1234567890) | `791fffcf9c1fadbac83fbcf210561e0c8f861d26082f3a78a262722c75af839f` |
| rina confirms receipt LOT-1 | `020211e3aac709cd60bd0776ccb97ba2490630d282d8acf7cb012b9f91a3cb5e` |
| seller claims 4 proceeds | `1d7ea8d58089a822b957e07cdbe04fa997762d7590941c3a80c12d3b9e3aef6e` |
| agus claims outbid refund 2.5 | `a2304ca702dec3865c790c8711993efce9efcae323f60c83a5e58d34488ec4d6` |
| dewi claims outbid refund 3 | `a90f36c2039ce3f4cfbf31575a86aaf382e8beaae46594a63dfa8dde192b7ada` |
| budi claims outbid refund 3.5 | `a99b9ebdb5f49f019f3e4791cc161cc067f122820925b26f6d47fac5854cff9c` |
| rina claims outbid refund 2 | `ce325ad6301ebdbea2c79b64297bcb2ca7df043cd785b498460e6118971e1085` |
| claim_refund LOT-3 (never shipped) | `0d55a0ffb469672083d502aa99afd4778a54fd3c998854d03689fa40df62c555` |
| agus claims 1 refund | `68e4a4b5977c9da44366eb7b1434755b7477cd71cf468142cbb59ed77668ef07` |

Final on-chain states (via `get_lot`): **LOT-1 Settled** (winner rina,
4 XLM, tracking note on-chain), **LOT-2 ClosedNoWinner**,
**LOT-3 Refunded** (agus refunded 1 XLM in full). All three settlement
paths proven on Stellar testnet.

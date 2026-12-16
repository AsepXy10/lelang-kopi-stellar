# Demo video script outline (2–3 min, English narration)

1. **(0:00–0:20) Hook** — coffee bags / Temanggung lots on screen.
   "I'm a coffee seller from Temanggung, Indonesia. Selling a coffee lot
   online means one side has to trust a stranger: ship first and risk
   never being paid, or demand payment upfront. This contract fixes that."
2. **(0:20–0:45) The product** — lot cards / contract interface.
   "Lelang Kopi Temanggung is a coffee-lot auction on Stellar. Lots are
   structured — village, altitude, varietal, process, cupping score —
   not free text. Every bid is escrowed in the Soroban contract, settled
   in XLM."
3. **(0:45–1:20) Bidding war** — LOT-1 Kledung, bids 2 → 4 XLM,
   stellar.expert tx pages.
   "Lot one, Kledung arabica: five bids, 2 to 4 XLM. Outbid bidders
   pull their refunds in full, any time. Rina won at 4 XLM — but I
   don't get paid yet."
4. **(1:20–1:50) Two-stage settlement** — mark_shipped tracking note,
   confirm_receipt, seller claim.
   "The payment stays locked until I ship — here's the courier tracking
   note on-chain — and the buyer confirms receipt. Only then can I
   claim the 4 XLM."
5. **(1:50–2:20) Protection paths** — LOT-2 no winner, LOT-3 refund.
   "Lot two got no bids and closed with no winner. Lot three shows the
   protection path: the seller never shipped, so after the deadline the
   winner claimed a full refund. And if a buyer never confirms, the
   seller is paid in full. No judge, no admin, no fee."
6. **(2:20–2:40) Close** — cargo test green, contract ID on screen.
   "Ten unit tests check the escrow invariant at every step. The
   contract is live on Stellar testnet — ID in the description. Coffee
   from Temanggung, payment locked until the beans arrive."

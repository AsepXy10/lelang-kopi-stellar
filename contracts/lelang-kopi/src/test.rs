use super::*;
use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::token::{Client as TokenClient, StellarAssetClient};

const XLM: i128 = 10_000_000; // stroops per XLM

struct Fixture {
    env: Env,
    contract: LelangKopiClient<'static>,
    token: TokenClient<'static>,
    seller: Address,
    rina: Address,
    agus: Address,
    dewi: Address,
    budi: Address,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = 1_000_000);

    let admin = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(admin);
    let token_id = sac.address();
    let contract_id = env.register(LelangKopi, (token_id.clone(),));

    let seller = Address::generate(&env);
    let rina = Address::generate(&env);
    let agus = Address::generate(&env);
    let dewi = Address::generate(&env);
    let budi = Address::generate(&env);
    let mint = StellarAssetClient::new(&env, &token_id);
    for who in [&seller, &rina, &agus, &dewi, &budi] {
        mint.mint(who, &(100 * XLM));
    }

    Fixture {
        contract: LelangKopiClient::new(&env, &contract_id),
        token: TokenClient::new(&env, &token_id),
        env,
        seller,
        rina,
        agus,
        dewi,
        budi,
    }
}

fn advance(f: &Fixture, secs: u64) {
    f.env
        .ledger()
        .with_mut(|li| li.timestamp += secs);
}

fn create_kledung(f: &Fixture) -> u64 {
    f.contract.create_lot(
        &f.seller,
        &String::from_str(&f.env, "Kledung"),
        &1400,
        &String::from_str(&f.env, "arabika"),
        &String::from_str(&f.env, "natural"),
        &10_000,
        &86,
        &2026,
        &(2 * XLM),
        &600,
        &60,
        &300,
        &300,
    )
}

#[test]
fn happy_path_settles_and_pays_seller() {
    let f = setup();
    let lot = create_kledung(&f);
    assert_eq!(lot, 1);

    // Bidding war: 2 -> 2.5 -> 3 -> 3.5 -> 4 XLM.
    f.contract.bid(&f.rina, &lot, &(2 * XLM));
    f.contract.bid(&f.agus, &lot, &(25 * XLM / 10));
    f.contract.bid(&f.dewi, &lot, &(3 * XLM));
    f.contract.bid(&f.budi, &lot, &(35 * XLM / 10));
    f.contract.bid(&f.rina, &lot, &(4 * XLM));

    let state = f.contract.get_lot(&lot);
    assert_eq!(state.bid_count, 5);
    assert_eq!(state.highest_bid, 4 * XLM);
    assert_eq!(state.highest_bidder, Some(f.rina.clone()));

    // Outbid refunds are claimable immediately, in full.
    assert_eq!(f.contract.claimable_of(&f.agus), 25 * XLM / 10);
    assert_eq!(f.contract.claimable_of(&f.dewi), 3 * XLM);
    assert_eq!(f.contract.claimable_of(&f.budi), 35 * XLM / 10);
    assert_eq!(f.contract.claimable_of(&f.rina), 2 * XLM);
    let budi_before = f.token.balance(&f.budi);
    assert_eq!(f.contract.claim(&f.budi), 35 * XLM / 10);
    assert_eq!(f.token.balance(&f.budi), budi_before + 35 * XLM / 10);

    // Close, ship with tracking note, buyer confirms, seller gets paid.
    advance(&f, 601);
    f.contract.close_lot(&lot);
    assert_eq!(f.contract.get_lot(&lot).status, LotStatus::AwaitingShipment);
    f.contract.mark_shipped(
        &f.seller,
        &lot,
        &String::from_str(&f.env, "JNE REG JT1234567890"),
    );
    let state = f.contract.get_lot(&lot);
    assert_eq!(state.status, LotStatus::AwaitingReceipt);
    assert_eq!(
        state.tracking_note,
        String::from_str(&f.env, "JNE REG JT1234567890")
    );
    f.contract.confirm_receipt(&f.rina, &lot);
    assert_eq!(f.contract.get_lot(&lot).status, LotStatus::Settled);
    assert_eq!(f.contract.claimable_of(&f.seller), 4 * XLM);
    let seller_before = f.token.balance(&f.seller);
    assert_eq!(f.contract.claim(&f.seller), 4 * XLM);
    assert_eq!(f.token.balance(&f.seller), seller_before + 4 * XLM);
}

#[test]
fn no_bids_closes_with_no_winner() {
    let f = setup();
    let lot = create_kledung(&f);
    advance(&f, 601);
    f.contract.close_lot(&lot);
    let state = f.contract.get_lot(&lot);
    assert_eq!(state.status, LotStatus::ClosedNoWinner);
    assert_eq!(state.highest_bidder, None);
}

#[test]
fn seller_never_ships_winner_refunded_in_full() {
    let f = setup();
    let lot = create_kledung(&f);
    f.contract.bid(&f.agus, &lot, &(2 * XLM));
    advance(&f, 601);
    f.contract.close_lot(&lot);

    // Too early: ship window still open.
    assert_eq!(
        f.contract.try_claim_refund(&lot),
        Err(Ok(Error::ShipDeadlineNotPassed))
    );
    // Seller can no longer ship after the deadline either.
    advance(&f, 301);
    assert_eq!(
        f.contract
            .try_mark_shipped(&f.seller, &lot, &String::from_str(&f.env, "late")),
        Err(Ok(Error::ShipDeadlinePassed))
    );
    f.contract.claim_refund(&lot);
    assert_eq!(f.contract.get_lot(&lot).status, LotStatus::Refunded);
    assert_eq!(f.contract.claimable_of(&f.agus), 2 * XLM);
    let before = f.token.balance(&f.agus);
    assert_eq!(f.contract.claim(&f.agus), 2 * XLM);
    assert_eq!(f.token.balance(&f.agus), before + 2 * XLM);
}

#[test]
fn buyer_never_confirms_seller_paid_after_deadline() {
    let f = setup();
    let lot = create_kledung(&f);
    f.contract.bid(&f.rina, &lot, &(2 * XLM));
    advance(&f, 601);
    f.contract.close_lot(&lot);
    f.contract
        .mark_shipped(&f.seller, &lot, &String::from_str(&f.env, "JNE REG X"));

    assert_eq!(
        f.contract.try_claim_seller_payment(&lot),
        Err(Ok(Error::ReceiptDeadlineNotPassed))
    );
    advance(&f, 301);
    f.contract.claim_seller_payment(&lot);
    assert_eq!(f.contract.get_lot(&lot).status, LotStatus::Settled);
    assert_eq!(f.contract.claimable_of(&f.seller), 2 * XLM);
}

#[test]
fn anti_snipe_extends_end_time() {
    let f = setup();
    let lot = create_kledung(&f);
    let end_before = f.contract.get_lot(&lot).end_time;
    // Bid 30s before the end, inside the 60s anti-snipe window.
    advance(&f, 570);
    f.contract.bid(&f.rina, &lot, &(2 * XLM));
    let end_after = f.contract.get_lot(&lot).end_time;
    assert!(end_after > end_before);
    // Bidding is still open at the original end time.
    advance(&f, 31);
    f.contract.bid(&f.agus, &lot, &(3 * XLM));
    assert_eq!(f.contract.get_lot(&lot).highest_bidder, Some(f.agus.clone()));
}

#[test]
fn bid_validation() {
    let f = setup();
    let lot = create_kledung(&f);
    // Below reserve.
    assert_eq!(
        f.contract.try_bid(&f.rina, &lot, &(XLM)),
        Err(Ok(Error::BidTooLow))
    );
    f.contract.bid(&f.rina, &lot, &(2 * XLM));
    // Must beat the standing bid, not just match it.
    assert_eq!(
        f.contract.try_bid(&f.agus, &lot, &(2 * XLM)),
        Err(Ok(Error::BidTooLow))
    );
    // After the end time.
    advance(&f, 601);
    assert_eq!(
        f.contract.try_bid(&f.agus, &lot, &(3 * XLM)),
        Err(Ok(Error::BiddingEnded))
    );
    // Unknown lot.
    assert_eq!(
        f.contract.try_bid(&f.agus, &99, &(3 * XLM)),
        Err(Ok(Error::LotNotFound))
    );
}

#[test]
fn close_before_end_rejected() {
    let f = setup();
    let lot = create_kledung(&f);
    assert_eq!(
        f.contract.try_close_lot(&lot),
        Err(Ok(Error::BiddingNotEnded))
    );
}

#[test]
fn only_seller_ships_only_winner_confirms() {
    let f = setup();
    let lot = create_kledung(&f);
    f.contract.bid(&f.rina, &lot, &(2 * XLM));
    advance(&f, 601);
    f.contract.close_lot(&lot);
    assert_eq!(
        f.contract
            .try_mark_shipped(&f.agus, &lot, &String::from_str(&f.env, "fake")),
        Err(Ok(Error::NotSeller))
    );
    f.contract
        .mark_shipped(&f.seller, &lot, &String::from_str(&f.env, "JNE REG X"));
    assert_eq!(
        f.contract.try_confirm_receipt(&f.agus, &lot),
        Err(Ok(Error::NotWinner))
    );
}

#[test]
fn claim_with_nothing_rejected_and_double_claim_rejected() {
    let f = setup();
    assert_eq!(
        f.contract.try_claim(&f.rina),
        Err(Ok(Error::NothingToClaim))
    );
    let lot = create_kledung(&f);
    f.contract.bid(&f.rina, &lot, &(2 * XLM));
    f.contract.bid(&f.agus, &lot, &(3 * XLM));
    assert_eq!(f.contract.claim(&f.rina), 2 * XLM);
    assert_eq!(
        f.contract.try_claim(&f.rina),
        Err(Ok(Error::NothingToClaim))
    );
}

#[test]
fn escrow_conservation_across_three_lots() {
    // Contract balance must always equal locked winning bids + claimable.
    let f = setup();
    let lot1 = create_kledung(&f);
    let lot2 = create_kledung(&f);
    let lot3 = create_kledung(&f);
    assert_eq!(f.contract.lot_count(), 3);

    f.contract.bid(&f.rina, &lot1, &(2 * XLM));
    f.contract.bid(&f.agus, &lot1, &(4 * XLM));
    f.contract.bid(&f.dewi, &lot3, &(2 * XLM));
    // lot2: no bids.
    advance(&f, 601);
    f.contract.close_lot(&lot1);
    f.contract.close_lot(&lot2);
    f.contract.close_lot(&lot3);
    f.contract
        .mark_shipped(&f.seller, &lot1, &String::from_str(&f.env, "JNE REG X"));
    f.contract.confirm_receipt(&f.agus, &lot1);
    advance(&f, 301);
    f.contract.claim_refund(&lot3);

    let contract_balance = f.token.balance(&f.contract.address);
    let claimable_total = f.contract.claimable_of(&f.seller)
        + f.contract.claimable_of(&f.rina)
        + f.contract.claimable_of(&f.agus)
        + f.contract.claimable_of(&f.dewi)
        + f.contract.claimable_of(&f.budi);
    // Everything is claimable now; nothing stays locked.
    assert_eq!(contract_balance, claimable_total);
    assert_eq!(contract_balance, 4 * XLM + 2 * XLM + 2 * XLM);
}

//! Lelang Kopi Temanggung — coffee-lot auction escrow on Stellar.
//!
//! A seller lists a structured coffee lot (village, altitude, varietal,
//! process, weight, cupping score, harvest year) with a reserve price and a
//! bidding window. Every bid is escrowed in this contract; outbid bidders
//! can pull their refund in full at any time, and a bid landing inside the
//! anti-snipe window extends the auction.
//!
//! Settlement is two-stage so neither side has to trust a stranger:
//! the winner's payment stays locked until the seller marks the lot shipped
//! (with a courier tracking note) AND the buyer confirms receipt. If the
//! seller never ships, the winner is refunded in full after the ship
//! deadline. If the buyer never confirms, the seller is paid in full after
//! the receipt deadline. No protocol fee, no admin, and nobody can cancel
//! a lot once a bid stands.
//!
//! Amounts are in the escrow token's smallest unit (stroops for native XLM
//! via its Stellar Asset Contract). Times are ledger timestamps in seconds.

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, symbol_short, token, Address, Env, String,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    LotNotFound = 1,
    LotNotOpen = 2,
    BiddingEnded = 3,
    BiddingNotEnded = 4,
    BidTooLow = 5,
    InvalidAmount = 6,
    InvalidWindow = 7,
    NotSeller = 8,
    NotWinner = 9,
    WrongStatus = 10,
    ShipDeadlinePassed = 11,
    ShipDeadlineNotPassed = 12,
    ReceiptDeadlineNotPassed = 13,
    NothingToClaim = 14,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum LotStatus {
    Open = 0,
    AwaitingShipment = 1,
    AwaitingReceipt = 2,
    Settled = 3,
    Refunded = 4,
    ClosedNoWinner = 5,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lot {
    pub seller: Address,
    pub village: String,
    pub altitude_m: u32,
    pub varietal: String,
    pub process: String,
    pub weight_grams: u32,
    pub cupping_score: u32,
    pub harvest_year: u32,
    pub reserve: i128,
    pub highest_bid: i128,
    pub highest_bidder: Option<Address>,
    pub bid_count: u32,
    pub end_time: u64,
    pub anti_snipe_secs: u64,
    pub ship_window_secs: u64,
    pub receipt_window_secs: u64,
    pub status: LotStatus,
    pub ship_deadline: u64,
    pub receipt_deadline: u64,
    pub tracking_note: String,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Token,
    NextLotId,
    Lot(u64),
    Claimable(Address),
}

// Keep lot entries alive well past any demo or production window.
const LOT_TTL_THRESHOLD: u32 = 100_000;
const LOT_TTL_EXTEND_TO: u32 = 1_000_000;

#[contract]
pub struct LelangKopi;

#[contractimpl]
impl LelangKopi {
    /// `token` is the escrow asset contract (native XLM SAC on testnet,
    /// or any SAC/stablecoin contract in production).
    pub fn __constructor(env: Env, token: Address) {
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage().instance().set(&DataKey::NextLotId, &1u64);
    }

    /// List a new coffee lot. Returns the lot id.
    #[allow(clippy::too_many_arguments)]
    pub fn create_lot(
        env: Env,
        seller: Address,
        village: String,
        altitude_m: u32,
        varietal: String,
        process: String,
        weight_grams: u32,
        cupping_score: u32,
        harvest_year: u32,
        reserve: i128,
        duration_secs: u64,
        anti_snipe_secs: u64,
        ship_window_secs: u64,
        receipt_window_secs: u64,
    ) -> Result<u64, Error> {
        seller.require_auth();
        if reserve <= 0 {
            return Err(Error::InvalidAmount);
        }
        if duration_secs == 0 || ship_window_secs == 0 || receipt_window_secs == 0 {
            return Err(Error::InvalidWindow);
        }
        let id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::NextLotId)
            .unwrap_or(1);
        let now = env.ledger().timestamp();
        let lot = Lot {
            seller,
            village,
            altitude_m,
            varietal,
            process,
            weight_grams,
            cupping_score,
            harvest_year,
            reserve,
            highest_bid: 0,
            highest_bidder: None,
            bid_count: 0,
            end_time: now + duration_secs,
            anti_snipe_secs,
            ship_window_secs,
            receipt_window_secs,
            status: LotStatus::Open,
            ship_deadline: 0,
            receipt_deadline: 0,
            tracking_note: String::from_str(&env, ""),
        };
        save_lot(&env, id, &lot);
        env.storage()
            .instance()
            .set(&DataKey::NextLotId, &(id + 1));
        env.events()
            .publish((symbol_short!("lot_new"), id), lot.reserve);
        Ok(id)
    }

    /// Place a bid. The full amount is escrowed immediately; the previous
    /// highest bidder's escrow becomes claimable in full.
    pub fn bid(env: Env, bidder: Address, lot_id: u64, amount: i128) -> Result<(), Error> {
        bidder.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let mut lot = load_lot(&env, lot_id)?;
        if lot.status != LotStatus::Open {
            return Err(Error::LotNotOpen);
        }
        let now = env.ledger().timestamp();
        if now >= lot.end_time {
            return Err(Error::BiddingEnded);
        }
        let minimum = if lot.bid_count == 0 {
            lot.reserve
        } else {
            lot.highest_bid + 1
        };
        if amount < minimum {
            return Err(Error::BidTooLow);
        }

        token_client(&env).transfer(&bidder, &env.current_contract_address(), &amount);

        if let Some(prev) = &lot.highest_bidder {
            add_claimable(&env, prev, lot.highest_bid);
        }
        lot.highest_bid = amount;
        lot.highest_bidder = Some(bidder.clone());
        lot.bid_count += 1;
        // Anti-snipe: a late bid pushes the end out so others can answer.
        if lot.end_time - now < lot.anti_snipe_secs {
            lot.end_time = now + lot.anti_snipe_secs;
        }
        save_lot(&env, lot_id, &lot);
        env.events()
            .publish((symbol_short!("bid"), lot_id, bidder), amount);
        Ok(())
    }

    /// Close bidding after the end time. Anyone may call this; the outcome
    /// is determined entirely by the lot state.
    pub fn close_lot(env: Env, lot_id: u64) -> Result<(), Error> {
        let mut lot = load_lot(&env, lot_id)?;
        if lot.status != LotStatus::Open {
            return Err(Error::LotNotOpen);
        }
        let now = env.ledger().timestamp();
        if now < lot.end_time {
            return Err(Error::BiddingNotEnded);
        }
        if lot.bid_count == 0 {
            lot.status = LotStatus::ClosedNoWinner;
        } else {
            lot.status = LotStatus::AwaitingShipment;
            lot.ship_deadline = now + lot.ship_window_secs;
        }
        save_lot(&env, lot_id, &lot);
        env.events()
            .publish((symbol_short!("lot_close"), lot_id), lot.highest_bid);
        Ok(())
    }

    /// Seller marks the lot shipped, recording the courier tracking note
    /// on-chain. Starts the buyer's receipt-confirmation window.
    pub fn mark_shipped(
        env: Env,
        seller: Address,
        lot_id: u64,
        tracking_note: String,
    ) -> Result<(), Error> {
        seller.require_auth();
        let mut lot = load_lot(&env, lot_id)?;
        if lot.seller != seller {
            return Err(Error::NotSeller);
        }
        if lot.status != LotStatus::AwaitingShipment {
            return Err(Error::WrongStatus);
        }
        let now = env.ledger().timestamp();
        if now > lot.ship_deadline {
            return Err(Error::ShipDeadlinePassed);
        }
        lot.status = LotStatus::AwaitingReceipt;
        lot.receipt_deadline = now + lot.receipt_window_secs;
        lot.tracking_note = tracking_note;
        save_lot(&env, lot_id, &lot);
        env.events()
            .publish((symbol_short!("shipped"), lot_id), lot.receipt_deadline);
        Ok(())
    }

    /// Buyer confirms the coffee arrived. The locked payment becomes
    /// claimable by the seller.
    pub fn confirm_receipt(env: Env, buyer: Address, lot_id: u64) -> Result<(), Error> {
        buyer.require_auth();
        let mut lot = load_lot(&env, lot_id)?;
        if lot.status != LotStatus::AwaitingReceipt {
            return Err(Error::WrongStatus);
        }
        if lot.highest_bidder.as_ref() != Some(&buyer) {
            return Err(Error::NotWinner);
        }
        lot.status = LotStatus::Settled;
        add_claimable(&env, &lot.seller.clone(), lot.highest_bid);
        save_lot(&env, lot_id, &lot);
        env.events()
            .publish((symbol_short!("settled"), lot_id), lot.highest_bid);
        Ok(())
    }

    /// Seller never shipped before the deadline: the winner's payment
    /// becomes claimable back in full. Anyone may trigger this; the funds
    /// can only go to the winner.
    pub fn claim_refund(env: Env, lot_id: u64) -> Result<(), Error> {
        let mut lot = load_lot(&env, lot_id)?;
        if lot.status != LotStatus::AwaitingShipment {
            return Err(Error::WrongStatus);
        }
        if env.ledger().timestamp() <= lot.ship_deadline {
            return Err(Error::ShipDeadlineNotPassed);
        }
        lot.status = LotStatus::Refunded;
        if let Some(winner) = &lot.highest_bidder.clone() {
            add_claimable(&env, winner, lot.highest_bid);
        }
        save_lot(&env, lot_id, &lot);
        env.events()
            .publish((symbol_short!("refunded"), lot_id), lot.highest_bid);
        Ok(())
    }

    /// Buyer never confirmed receipt before the deadline: the payment
    /// becomes claimable by the seller. Anyone may trigger this; the funds
    /// can only go to the seller.
    pub fn claim_seller_payment(env: Env, lot_id: u64) -> Result<(), Error> {
        let mut lot = load_lot(&env, lot_id)?;
        if lot.status != LotStatus::AwaitingReceipt {
            return Err(Error::WrongStatus);
        }
        if env.ledger().timestamp() <= lot.receipt_deadline {
            return Err(Error::ReceiptDeadlineNotPassed);
        }
        lot.status = LotStatus::Settled;
        add_claimable(&env, &lot.seller.clone(), lot.highest_bid);
        save_lot(&env, lot_id, &lot);
        env.events()
            .publish((symbol_short!("settled"), lot_id), lot.highest_bid);
        Ok(())
    }

    /// Pull everything claimable by `address` (outbid refunds, sale
    /// proceeds, never-ship refunds). Returns the amount paid out.
    pub fn claim(env: Env, address: Address) -> Result<i128, Error> {
        address.require_auth();
        let key = DataKey::Claimable(address.clone());
        let amount: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        if amount <= 0 {
            return Err(Error::NothingToClaim);
        }
        env.storage().persistent().set(&key, &0i128);
        token_client(&env).transfer(&env.current_contract_address(), &address, &amount);
        env.events()
            .publish((symbol_short!("claim"), address), amount);
        Ok(amount)
    }

    // ---- Views ----

    pub fn get_lot(env: Env, lot_id: u64) -> Result<Lot, Error> {
        load_lot(&env, lot_id)
    }

    pub fn lot_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::NextLotId)
            .unwrap_or(1)
            - 1
    }

    pub fn claimable_of(env: Env, address: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::Claimable(address))
            .unwrap_or(0)
    }

    pub fn token(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Token).unwrap()
    }
}

fn token_client(env: &Env) -> token::Client<'_> {
    let token: Address = env.storage().instance().get(&DataKey::Token).unwrap();
    token::Client::new(env, &token)
}

fn load_lot(env: &Env, lot_id: u64) -> Result<Lot, Error> {
    env.storage()
        .persistent()
        .get(&DataKey::Lot(lot_id))
        .ok_or(Error::LotNotFound)
}

fn save_lot(env: &Env, lot_id: u64, lot: &Lot) {
    let key = DataKey::Lot(lot_id);
    env.storage().persistent().set(&key, lot);
    env.storage()
        .persistent()
        .extend_ttl(&key, LOT_TTL_THRESHOLD, LOT_TTL_EXTEND_TO);
}

fn add_claimable(env: &Env, address: &Address, amount: i128) {
    if amount <= 0 {
        return;
    }
    let key = DataKey::Claimable(address.clone());
    let current: i128 = env.storage().persistent().get(&key).unwrap_or(0);
    env.storage().persistent().set(&key, &(current + amount));
    env.storage()
        .persistent()
        .extend_ttl(&key, LOT_TTL_THRESHOLD, LOT_TTL_EXTEND_TO);
}

#[cfg(test)]
mod test;

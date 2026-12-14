use anchor_lang::prelude::*;

use crate::constants::*;

/// Everything the program needs to know, public on chain. Changed only by the admin (the deployer's
/// wallet, a key that never lives on a server).
#[account]
#[derive(InitSpace)]
pub struct Config {
    pub admin: Pubkey,
    /// The ONE Core collection of boosters and cards.
    pub collection: Pubkey,
    /// The « Claimed » certificates' Core collection.
    pub claimed_collection: Pubkey,
    /// Where delivery payments go.
    pub treasury: Pubkey,
    pub bome_mint: Pubkey,
    pub usdc_mint: Pubkey,
    pub paused: u8,
    /// Reveals done; once > 0 the card table and the stock are frozen.
    pub revealed: u32,
    /// Booster metadata: `<base>0.json` sealed (what the Candy Machine mints), `<base>1.json` Holo Rare,
    /// `<base>2.json` Legendary, `<base>3.json` Hyper — same length, so a reveal never resizes the NFT.
    #[max_len(MAX_URI)]
    pub booster_uri_base: String,
    /// Card metadata: `<base><number>.json`.
    #[max_len(MAX_URI)]
    pub card_uri_base: String,
    /// Certificate metadata: `<base><number>.json`.
    #[max_len(MAX_URI)]
    pub cert_uri_base: String,
    /// Lamports the user adds to ORAO's client account with every randomness request (fee + rent).
    pub vrf_topup_lamports: u64,
    /// Delivery: base price for one card and price per extra card, by zone × coin, in the coin's units.
    pub ship_base: [u64; PRICES],
    pub ship_per_card: [u64; PRICES],
    /// The card table: index → printed number and rarity.
    pub card_count: u8,
    pub card_numbers: [u16; MAX_CARDS],
    pub card_rarity: [u8; MAX_CARDS],
    pub bump: u8,
    pub authority_bump: u8,
    pub vrf_bump: u8,
}

/// What is left to draw. Every draw is weighted by what remains, so the totals land exactly.
#[account]
#[derive(InitSpace)]
pub struct Stock {
    /// Boosters left per tier, indexed by rarity code (1 Holo Rare, 2 Legendary, 3 Hyper; 0 unused).
    pub tier_remaining: [u32; 4],
    /// Copies left per card index.
    pub card_remaining: [u32; MAX_CARDS],
    pub bump: u8,
}

/// The card names (fixed 24-byte slots, zero-padded), used in the NFTs' on-chain names.
#[account]
#[derive(InitSpace)]
pub struct Names {
    pub bytes: [u8; NAMES_BYTES],
    pub bump: u8,
}

/// One booster's journey. A state never goes back: no booster is ever drawn twice.
#[account]
#[derive(InitSpace)]
pub struct Booster {
    pub asset: Pubkey,
    pub status: u8,
    /// Rarity code of its holo slot, set by the reveal.
    pub tier: u8,
    /// The wallet that ripped it (the cards are created for it).
    pub owner: Pubkey,
    /// Card indexes drawn at the rip (slot 10 = the holo slot).
    pub cards: [u8; CARDS_PER_BOOSTER],
    pub bump: u8,
}

/// ORAO's « client state »: the PDA that signs our randomness requests (registered once with ORAO).
#[account]
#[derive(InitSpace)]
pub struct VrfState {
    pub bump: u8,
}

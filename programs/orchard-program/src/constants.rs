//! ORCHARD program constants (SMOL CARDS boosters, codename until launch). Spec:
//! smolcards-physical/SPEC_onchain_smolcards.md § 12.

/// PDA seeds.
pub const SEED_CONFIG: &[u8] = b"config";
pub const SEED_STOCK: &[u8] = b"stock";
pub const SEED_NAMES: &[u8] = b"names";
/// The program's authority: update delegate of the collections. No key exists for it.
pub const SEED_AUTHORITY: &[u8] = b"authority";
/// ORAO's « client state » PDA: signs our randomness requests.
pub const SEED_VRF: &[u8] = b"vrf";
pub const SEED_BOOSTER: &[u8] = b"booster";
pub const SEED_CARD: &[u8] = b"card";
pub const SEED_CERT: &[u8] = b"cert";

/// Domain tags of the VRF seeds: one reveal and one rip per booster, ever (ORAO refuses a reused seed).
pub const TAG_REVEAL: &[u8] = b"orchard-reveal";
pub const TAG_RIP: &[u8] = b"orchard-rip";

/// Card table capacity (88 numbered cards + the hyper rare use 89).
pub const MAX_CARDS: usize = 96;
pub const MAX_NAME: usize = 24;
pub const NAMES_BYTES: usize = MAX_CARDS * MAX_NAME;
pub const MAX_URI: usize = 200;
pub const MAX_PREFIX: usize = 16;

pub const CARDS_PER_BOOSTER: usize = 10;
pub const COMMONS_PER_BOOSTER: usize = 9;
/// Cards burned in one claim transaction (the rest of a booster goes in a second claim).
pub const MAX_CLAIM: usize = 10;

/// Rarity codes. A booster's tier is the rarity of its holo slot: RARE, LEGENDARY or HYPER.
pub const R_COMMON: u8 = 0;
pub const R_RARE: u8 = 1;
pub const R_LEGENDARY: u8 = 2;
pub const R_HYPER: u8 = 3;

/// Booster states — they only move forward, so a booster can never be drawn twice.
pub const S_REVEAL_REQUESTED: u8 = 1;
pub const S_REVEALED: u8 = 2;
pub const S_RIP_REQUESTED: u8 = 3;
pub const S_DRAWN: u8 = 4;
pub const S_OPENED: u8 = 5;
/// The booster NFT vanished before its reveal landed (burned by its owner): nothing was drawn.
pub const S_VOID: u8 = 9;

/// Pause bits (admin).
pub const P_REVEAL: u8 = 1;
pub const P_RIP: u8 = 2;
pub const P_CLAIM: u8 = 4;

/// Delivery table: zones (0 US · 1 EU · 2 rest of the world) × coins (0 SOL · 1 $BOME · 2 USDC).
pub const ZONES: usize = 3;
pub const COINS: usize = 3;
pub const PRICES: usize = ZONES * COINS;

pub const SPL_TOKEN: anchor_lang::prelude::Pubkey = anchor_lang::prelude::pubkey!("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");

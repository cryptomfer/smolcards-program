//! Admin instructions — signed by the admin wallet (the deployer, a local key), all public on chain.
use anchor_lang::prelude::*;

use crate::constants::*;
use crate::error::OrchardError;
use crate::state::*;

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct InitArgs {
    pub collection: Pubkey,
    pub claimed_collection: Pubkey,
    pub treasury: Pubkey,
    pub bome_mint: Pubkey,
    pub usdc_mint: Pubkey,
    pub booster_uri_base: String,
    pub card_uri_base: String,
    pub cert_uri_base: String,
    pub vrf_topup_lamports: u64,
}

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(init, payer = admin, space = 8 + Config::INIT_SPACE, seeds = [SEED_CONFIG], bump)]
    pub config: Box<Account<'info, Config>>,
    #[account(init, payer = admin, space = 8 + Stock::INIT_SPACE, seeds = [SEED_STOCK], bump)]
    pub stock: Box<Account<'info, Stock>>,
    #[account(init, payer = admin, space = 8 + Names::INIT_SPACE, seeds = [SEED_NAMES], bump)]
    pub names: Box<Account<'info, Names>>,
    #[account(init, payer = admin, space = 8 + VrfState::INIT_SPACE, seeds = [SEED_VRF], bump)]
    pub vrf_state: Account<'info, VrfState>,
    /// CHECK: the program's authority PDA — only its bump is recorded here.
    #[account(seeds = [SEED_AUTHORITY], bump)]
    pub authority: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

fn check_uri(s: &str) -> Result<()> {
    require!(s.len() <= MAX_URI - 9, OrchardError::TooLong);
    Ok(())
}

pub fn handle_initialize(ctx: Context<Initialize>, args: InitArgs) -> Result<()> {
    check_uri(&args.booster_uri_base)?;
    check_uri(&args.card_uri_base)?;
    check_uri(&args.cert_uri_base)?;
    let c = &mut ctx.accounts.config;
    c.admin = ctx.accounts.admin.key();
    c.collection = args.collection;
    c.claimed_collection = args.claimed_collection;
    c.treasury = args.treasury;
    c.bome_mint = args.bome_mint;
    c.usdc_mint = args.usdc_mint;
    c.paused = P_REVEAL | P_RIP | P_CLAIM;
    c.revealed = 0;
    c.booster_uri_base = args.booster_uri_base;
    c.card_uri_base = args.card_uri_base;
    c.cert_uri_base = args.cert_uri_base;
    c.vrf_topup_lamports = args.vrf_topup_lamports;
    c.ship_base = [u64::MAX; PRICES];
    c.ship_per_card = [0; PRICES];
    c.card_count = 0;
    c.bump = ctx.bumps.config;
    c.authority_bump = ctx.bumps.authority;
    c.vrf_bump = ctx.bumps.vrf_state;
    ctx.accounts.stock.bump = ctx.bumps.stock;
    ctx.accounts.names.bump = ctx.bumps.names;
    ctx.accounts.vrf_state.bump = ctx.bumps.vrf_state;
    Ok(())
}

#[derive(Accounts)]
pub struct AdminConfig<'info> {
    pub admin: Signer<'info>,
    #[account(mut, seeds = [SEED_CONFIG], bump = config.bump, has_one = admin @ OrchardError::NotAdmin)]
    pub config: Box<Account<'info, Config>>,
}

/// One admin instruction for every setting (one instruction instead of four keeps the program small —
/// owner: « le moins cher possible »).
#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub enum ConfigUpdate {
    /// The card table (frozen after the first reveal): printed numbers and rarities, by index.
    Cards { numbers: Vec<u16>, rarity: Vec<u8> },
    /// Metadata bases. The booster base is frozen after the first reveal (sealed boosters point at it).
    Uris { booster: String, card: String, cert: String },
    /// Delivery prices by zone × coin: base for one card, plus per extra card.
    Prices { base: [u64; PRICES], per_card: [u64; PRICES] },
    /// Pause bits, the VRF top-up, the treasury, the admin.
    Params { paused: u8, vrf_topup_lamports: u64, treasury: Pubkey, new_admin: Pubkey },
}

pub fn handle_configure(ctx: Context<AdminConfig>, update: ConfigUpdate) -> Result<()> {
    let c = &mut ctx.accounts.config;
    match update {
        ConfigUpdate::Cards { numbers, rarity } => {
            require!(c.revealed == 0, OrchardError::StockLocked);
            require!(!numbers.is_empty() && numbers.len() <= MAX_CARDS && numbers.len() == rarity.len(), OrchardError::BadCards);
            require!(rarity.iter().all(|&r| r <= R_HYPER), OrchardError::BadCards);
            for (i, n) in numbers.iter().enumerate() {
                require!(*n > 0 && !numbers[..i].contains(n), OrchardError::BadCards);
            }
            c.card_numbers = [0; MAX_CARDS];
            c.card_rarity = [0; MAX_CARDS];
            c.card_numbers[..numbers.len()].copy_from_slice(&numbers);
            c.card_rarity[..rarity.len()].copy_from_slice(&rarity);
            c.card_count = numbers.len() as u8;
        }
        ConfigUpdate::Uris { booster, card, cert } => {
            check_uri(&booster)?;
            check_uri(&card)?;
            check_uri(&cert)?;
            if c.revealed > 0 {
                require!(c.booster_uri_base == booster, OrchardError::StockLocked);
            }
            c.booster_uri_base = booster;
            c.card_uri_base = card;
            c.cert_uri_base = cert;
        }
        ConfigUpdate::Prices { base, per_card } => {
            c.ship_base = base;
            c.ship_per_card = per_card;
        }
        ConfigUpdate::Params { paused, vrf_topup_lamports, treasury, new_admin } => {
            c.paused = paused & (P_REVEAL | P_RIP | P_CLAIM);
            c.vrf_topup_lamports = vrf_topup_lamports;
            c.treasury = treasury;
            c.admin = new_admin;
        }
    }
    Ok(())
}

#[derive(Accounts)]
pub struct AdminStock<'info> {
    pub admin: Signer<'info>,
    #[account(seeds = [SEED_CONFIG], bump = config.bump, has_one = admin @ OrchardError::NotAdmin)]
    pub config: Box<Account<'info, Config>>,
    #[account(mut, seeds = [SEED_STOCK], bump = stock.bump)]
    pub stock: Box<Account<'info, Stock>>,
}

/// The exact quantities (frozen after the first reveal). They must add up: every booster has one tier,
/// each tier's holo cards match its boosters, and there are exactly 9 commons per booster.
pub fn handle_set_stock(ctx: Context<AdminStock>, tiers: [u32; 3], cards: Vec<u32>) -> Result<()> {
    let c = &ctx.accounts.config;
    require!(c.revealed == 0, OrchardError::StockLocked);
    let n = c.card_count as usize;
    require!(n > 0 && cards.len() == n, OrchardError::BadCards);
    let boosters: u64 = tiers.iter().map(|&t| t as u64).sum();
    require!(boosters > 0, OrchardError::BadStock);
    let mut per_rarity = [0u64; 4];
    for i in 0..n {
        per_rarity[c.card_rarity[i] as usize] += cards[i] as u64;
    }
    require!(per_rarity[R_COMMON as usize] == boosters * COMMONS_PER_BOOSTER as u64, OrchardError::BadStock);
    require!(per_rarity[R_RARE as usize] == tiers[0] as u64, OrchardError::BadStock);
    require!(per_rarity[R_LEGENDARY as usize] == tiers[1] as u64, OrchardError::BadStock);
    require!(per_rarity[R_HYPER as usize] == tiers[2] as u64, OrchardError::BadStock);
    let s = &mut ctx.accounts.stock;
    s.tier_remaining = [0, tiers[0], tiers[1], tiers[2]];
    s.card_remaining = [0; MAX_CARDS];
    s.card_remaining[..n].copy_from_slice(&cards);
    Ok(())
}

#[derive(Accounts)]
pub struct AdminNames<'info> {
    pub admin: Signer<'info>,
    #[account(seeds = [SEED_CONFIG], bump = config.bump, has_one = admin @ OrchardError::NotAdmin)]
    pub config: Box<Account<'info, Config>>,
    #[account(mut, seeds = [SEED_NAMES], bump = names.bump)]
    pub names: Box<Account<'info, Names>>,
}

/// Card names, written in chunks starting at index `start`.
pub fn handle_set_names(ctx: Context<AdminNames>, start: u8, names: Vec<String>) -> Result<()> {
    let start = start as usize;
    require!(start + names.len() <= MAX_CARDS, OrchardError::BadCards);
    let bytes = &mut ctx.accounts.names.bytes;
    for (k, name) in names.iter().enumerate() {
        let b = name.as_bytes();
        require!(b.len() <= MAX_NAME, OrchardError::TooLong);
        let at = (start + k) * MAX_NAME;
        bytes[at..at + MAX_NAME].fill(0);
        bytes[at..at + b.len()].copy_from_slice(b);
    }
    Ok(())
}

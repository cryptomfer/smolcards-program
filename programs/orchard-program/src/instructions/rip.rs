//! Rip: the owner burns the sealed booster and randomness is requested; ORAO's callback draws the 10
//! cards from the on-chain stock and records them (a small write that cannot fail); then the owner
//! signs `open_cards`, which creates the 10 Core cards in their wallet (they pay the rent directly).
use anchor_lang::prelude::*;
use orao_solana_vrf_cb::{
    program::OraoVrfCb,
    state::{
        client::{Callback, Client, RemainingAccount},
        network_state::NetworkState,
        request::RequestAccount,
    },
    CB_CLIENT_ACCOUNT_SEED, CB_CONFIG_ACCOUNT_SEED, CB_REQUEST_ACCOUNT_SEED,
};

use crate::constants::*;
use crate::mplcore::{burn_v1, create_v2, MPL_CORE};
use crate::error::OrchardError;
use crate::instructions::vrf;
use crate::logic::*;
use crate::state::*;

#[derive(Accounts)]
pub struct RequestRip<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,
    #[account(seeds = [SEED_CONFIG], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,
    #[account(seeds = [SEED_STOCK], bump = stock.bump)]
    pub stock: Box<Account<'info, Stock>>,
    #[account(mut, seeds = [SEED_BOOSTER, booster.asset.as_ref()], bump = booster.bump)]
    pub booster: Box<Account<'info, Booster>>,
    /// CHECK: the booster's NFT, read and burned in the handler.
    #[account(mut, address = booster.asset)]
    pub asset: UncheckedAccount<'info>,
    /// CHECK: the collection (its counters change when the booster burns).
    #[account(mut, address = config.collection)]
    pub collection: UncheckedAccount<'info>,
    /// CHECK: Metaplex Core.
    #[account(address = MPL_CORE)]
    pub mpl_core_program: UncheckedAccount<'info>,
    #[account(mut, seeds = [SEED_VRF], bump = vrf_state.bump)]
    pub vrf_state: Account<'info, VrfState>,
    #[account(
        mut,
        seeds = [CB_CLIENT_ACCOUNT_SEED, crate::ID.as_ref(), vrf_state.key().as_ref()],
        seeds::program = orao_solana_vrf_cb::ID,
        bump = client.bump,
    )]
    pub client: Account<'info, Client>,
    #[account(mut, seeds = [CB_CONFIG_ACCOUNT_SEED], seeds::program = orao_solana_vrf_cb::ID, bump = network_state.bump)]
    pub network_state: Account<'info, NetworkState>,
    /// CHECK: ORAO's treasury, asserted by ORAO's CPI.
    #[account(mut)]
    pub vrf_treasury: UncheckedAccount<'info>,
    /// CHECK: the request account ORAO creates, asserted by ORAO's CPI.
    #[account(mut)]
    pub request: UncheckedAccount<'info>,
    pub vrf: Program<'info, OraoVrfCb>,
    pub system_program: Program<'info, System>,
}

pub fn handle_request_rip(ctx: Context<RequestRip>) -> Result<()> {
    let config = &ctx.accounts.config;
    require!(config.paused & P_RIP == 0, OrchardError::Paused);
    require!(ctx.accounts.booster.status == S_REVEALED, OrchardError::WrongStep);
    let asset = read_asset(&ctx.accounts.asset.to_account_info(), &config.collection)?;
    require_keys_eq!(asset.owner, ctx.accounts.owner.key(), OrchardError::NotOwner);

    burn_v1(
        &ctx.accounts.mpl_core_program.to_account_info(),
        &ctx.accounts.asset.to_account_info(),
        &ctx.accounts.collection.to_account_info(),
        &ctx.accounts.owner.to_account_info(),
        &ctx.accounts.owner.to_account_info(),
        &ctx.accounts.system_program.to_account_info(),
    )?;

    let b = &mut ctx.accounts.booster;
    b.owner = ctx.accounts.owner.key();
    b.status = S_RIP_REQUESTED;
    let asset_key = b.asset;

    let callback = Callback::from_instruction_data(&crate::instruction::OnRip {})
        .with_remaining_account(RemainingAccount::writable(
            b.key(),
            vec![SEED_BOOSTER.to_vec(), asset_key.to_bytes().to_vec(), vec![b.bump]],
        ))
        .with_remaining_account(RemainingAccount::writable(ctx.accounts.stock.key(), vec![SEED_STOCK.to_vec(), vec![ctx.accounts.stock.bump]]))
        .with_remaining_account(RemainingAccount::readonly(config.key()));

    vrf::request(
        vrf::VrfAccounts {
            payer: &ctx.accounts.owner.to_account_info(),
            vrf_program: &ctx.accounts.vrf.to_account_info(),
            vrf_state: &ctx.accounts.vrf_state.to_account_info(),
            vrf_state_bump: ctx.accounts.vrf_state.bump,
            client: &ctx.accounts.client.to_account_info(),
            network_state: &ctx.accounts.network_state.to_account_info(),
            treasury: &ctx.accounts.vrf_treasury.to_account_info(),
            request: &ctx.accounts.request.to_account_info(),
            system_program: &ctx.accounts.system_program.to_account_info(),
        },
        config.vrf_topup_lamports,
        vrf_seed(TAG_RIP, &asset_key),
        callback,
        vec![],
    )
}

/// Records the drawn cards. Never fails on a legitimate call (a settled booster is left alone; a stock
/// shortage — impossible when the stock adds up — leaves the booster waiting instead of failing).
fn apply_rip(booster: &mut Account<Booster>, stock: &mut Account<Stock>, config: &Account<Config>, randomness: &[u8; 64]) {
    if booster.status != S_RIP_REQUESTED {
        return;
    }
    if let Some(cards) = draw_booster(config, stock, booster.tier, randomness) {
        booster.cards = cards;
        booster.status = S_DRAWN;
    } else {
        msg!("orchard: stock shortage");
    }
}

#[derive(Accounts)]
pub struct OnRip<'info> {
    /// ORAO's client PDA signs the callback — the only caller allowed.
    #[account(
        signer,
        seeds = [CB_CLIENT_ACCOUNT_SEED, crate::ID.as_ref(), client.state.as_ref()],
        bump = client.bump,
        seeds::program = orao_solana_vrf_cb::ID,
        has_one = state,
    )]
    pub client: Account<'info, Client>,
    #[account(mut, seeds = [SEED_VRF], bump = state.bump)]
    pub state: Account<'info, VrfState>,
    #[account(seeds = [CB_CONFIG_ACCOUNT_SEED], bump = network_state.bump, seeds::program = orao_solana_vrf_cb::ID)]
    pub network_state: Account<'info, NetworkState>,
    #[account(seeds = [CB_REQUEST_ACCOUNT_SEED, client.key().as_ref(), request.seed()], bump = request.bump, seeds::program = orao_solana_vrf_cb::ID)]
    pub request: Account<'info, RequestAccount>,
    #[account(mut, seeds = [SEED_BOOSTER, booster.asset.as_ref()], bump = booster.bump)]
    pub booster: Box<Account<'info, Booster>>,
    #[account(mut, seeds = [SEED_STOCK], bump = stock.bump)]
    pub stock: Box<Account<'info, Stock>>,
    #[account(seeds = [SEED_CONFIG], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,
}

pub fn handle_on_rip(ctx: Context<OnRip>) -> Result<()> {
    let a = ctx.accounts;
    require!(*a.request.seed() == vrf_seed(TAG_RIP, &a.booster.asset), OrchardError::WrongRequest);
    let randomness = a.request.fulfilled().ok_or(OrchardError::NotFulfilled)?.randomness;
    apply_rip(&mut a.booster, &mut a.stock, &a.config, &randomness);
    Ok(())
}

/// Anyone can finish a rip's draw from ORAO's fulfilled randomness if the callback never ran.
#[derive(Accounts)]
pub struct SettleRip<'info> {
    #[account(seeds = [SEED_VRF], bump = vrf_state.bump)]
    pub vrf_state: Account<'info, VrfState>,
    #[account(
        seeds = [CB_CLIENT_ACCOUNT_SEED, crate::ID.as_ref(), vrf_state.key().as_ref()],
        seeds::program = orao_solana_vrf_cb::ID,
        bump = client.bump,
    )]
    pub client: Account<'info, Client>,
    #[account(seeds = [CB_REQUEST_ACCOUNT_SEED, client.key().as_ref(), request.seed()], bump = request.bump, seeds::program = orao_solana_vrf_cb::ID)]
    pub request: Account<'info, RequestAccount>,
    #[account(mut, seeds = [SEED_BOOSTER, booster.asset.as_ref()], bump = booster.bump)]
    pub booster: Box<Account<'info, Booster>>,
    #[account(mut, seeds = [SEED_STOCK], bump = stock.bump)]
    pub stock: Box<Account<'info, Stock>>,
    #[account(seeds = [SEED_CONFIG], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,
}

pub fn handle_settle_rip(ctx: Context<SettleRip>) -> Result<()> {
    let a = ctx.accounts;
    require!(*a.request.seed() == vrf_seed(TAG_RIP, &a.booster.asset), OrchardError::WrongRequest);
    let randomness = a.request.fulfilled().ok_or(OrchardError::NotFulfilled)?.randomness;
    apply_rip(&mut a.booster, &mut a.stock, &a.config, &randomness);
    Ok(())
}

/// The owner opens the drawn booster: its 10 cards are created as Core NFTs in their wallet, at
/// addresses derived from the booster and the slot (the program signs for them — no key exists).
/// remaining_accounts = the 10 card addresses, slot order.
#[derive(Accounts)]
pub struct OpenCards<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,
    #[account(seeds = [SEED_CONFIG], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,
    #[account(seeds = [SEED_NAMES], bump = names.bump)]
    pub names: Box<Account<'info, Names>>,
    #[account(mut, seeds = [SEED_BOOSTER, booster.asset.as_ref()], bump = booster.bump, has_one = owner @ OrchardError::NotOwner)]
    pub booster: Box<Account<'info, Booster>>,
    /// CHECK: the collection (cards join it).
    #[account(mut, address = config.collection)]
    pub collection: UncheckedAccount<'info>,
    /// CHECK: the program's authority PDA (update delegate of the collection).
    #[account(seeds = [SEED_AUTHORITY], bump = config.authority_bump)]
    pub authority: UncheckedAccount<'info>,
    /// CHECK: Metaplex Core.
    #[account(address = MPL_CORE)]
    pub mpl_core_program: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

pub fn handle_open_cards<'info>(ctx: Context<'info, OpenCards<'info>>) -> Result<()> {
    let a = &ctx.accounts;
    require!(a.booster.status == S_DRAWN, OrchardError::WrongStep);
    require!(ctx.remaining_accounts.len() == CARDS_PER_BOOSTER, OrchardError::WrongAccount);
    let booster_asset = a.booster.asset;
    let authority_seeds: &[&[u8]] = &[SEED_AUTHORITY, &[a.config.authority_bump]];
    for slot in 0..CARDS_PER_BOOSTER {
        let card_info = &ctx.remaining_accounts[slot];
        let slot_b = [slot as u8];
        let (expected, bump) = Pubkey::find_program_address(&[SEED_CARD, booster_asset.as_ref(), &slot_b], &crate::ID);
        require_keys_eq!(card_info.key(), expected, OrchardError::WrongAccount);
        let idx = a.booster.cards[slot] as usize;
        let number = a.config.card_numbers[idx];
        let card_seeds: &[&[u8]] = &[SEED_CARD, booster_asset.as_ref(), &slot_b, &[bump]];
        create_v2(
            &a.mpl_core_program.to_account_info(),
            card_info,
            &a.collection.to_account_info(),
            &a.authority.to_account_info(),
            &a.owner.to_account_info(),
            &a.owner.to_account_info(),
            &a.system_program.to_account_info(),
            &nft_name(&a.names, idx, number, false),
            &uri_of(&a.config.card_uri_base, number),
            &[card_seeds, authority_seeds],
        )?;
    }
    ctx.accounts.booster.status = S_OPENED;
    Ok(())
}

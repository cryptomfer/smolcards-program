//! Reveal: right after the mint, the booster's tier (its holo slot's rarity) is drawn on chain and the
//! booster points at its tier's metadata. Requested in the mint transaction; ORAO's callback settles it.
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
use crate::mplcore::{update_uri, MPL_CORE};
use crate::error::OrchardError;
use crate::instructions::vrf;
use crate::logic::*;
use crate::state::*;

#[derive(Accounts)]
pub struct RequestReveal<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(seeds = [SEED_CONFIG], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,
    #[account(seeds = [SEED_STOCK], bump = stock.bump)]
    pub stock: Box<Account<'info, Stock>>,
    #[account(init, payer = payer, space = 8 + Booster::INIT_SPACE, seeds = [SEED_BOOSTER, asset.key().as_ref()], bump)]
    pub booster: Box<Account<'info, Booster>>,
    /// CHECK: read and checked in the handler (a sealed booster of the collection).
    #[account(mut)]
    pub asset: UncheckedAccount<'info>,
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

pub fn handle_request_reveal(ctx: Context<RequestReveal>) -> Result<()> {
    let config = &ctx.accounts.config;
    require!(config.paused & P_REVEAL == 0, OrchardError::Paused);
    let asset_key = ctx.accounts.asset.key();
    let asset = read_asset(&ctx.accounts.asset.to_account_info(), &config.collection)?;
    require!(asset.uri == uri_of(&config.booster_uri_base, 0), OrchardError::NotABooster);

    let b = &mut ctx.accounts.booster;
    b.asset = asset_key;
    b.status = S_REVEAL_REQUESTED;
    b.bump = ctx.bumps.booster;

    let callback = Callback::from_instruction_data(&crate::instruction::OnReveal {})
        .with_remaining_account(RemainingAccount::writable(
            b.key(),
            vec![SEED_BOOSTER.to_vec(), asset_key.to_bytes().to_vec(), vec![b.bump]],
        ))
        .with_remaining_account(RemainingAccount::writable(ctx.accounts.stock.key(), vec![SEED_STOCK.to_vec(), vec![ctx.accounts.stock.bump]]))
        .with_remaining_account(RemainingAccount::writable(config.key(), vec![SEED_CONFIG.to_vec(), vec![config.bump]]))
        .with_remaining_account(RemainingAccount::arbitrary_writable(asset_key))
        .with_remaining_account(RemainingAccount::readonly(config.collection))
        .with_remaining_account(RemainingAccount::writable(
            Pubkey::create_program_address(&[SEED_AUTHORITY, &[config.authority_bump]], &crate::ID).map_err(|_| error!(OrchardError::WrongAccount))?,
            vec![SEED_AUTHORITY.to_vec(), vec![config.authority_bump]],
        ))
        .with_remaining_account(RemainingAccount::readonly(MPL_CORE))
        .with_remaining_account(RemainingAccount::readonly(anchor_lang::system_program::ID));

    vrf::request(
        vrf::VrfAccounts {
            payer: &ctx.accounts.payer.to_account_info(),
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
        vrf_seed(TAG_REVEAL, &asset_key),
        callback,
        vec![ctx.accounts.asset.to_account_info()],
    )
}

/// The accounts a reveal is settled with — by ORAO's callback (`OnReveal`) or by anyone (`SettleReveal`).
pub struct RevealTargets<'a, 'info> {
    pub booster: &'a mut Account<'info, Booster>,
    pub stock: &'a mut Account<'info, Stock>,
    pub config: &'a mut Account<'info, Config>,
    pub asset: &'a AccountInfo<'info>,
    pub collection: &'a AccountInfo<'info>,
    pub authority: &'a AccountInfo<'info>,
    pub mpl_core_program: &'a AccountInfo<'info>,
    pub system_program: &'a AccountInfo<'info>,
}

/// Draws the tier and points the booster at its tier's metadata. Never fails on a legitimate call:
/// a booster already settled is left alone, a booster burned before its reveal is marked void.
fn apply_reveal(t: RevealTargets, randomness: &[u8; 64]) -> Result<()> {
    if t.booster.status != S_REVEAL_REQUESTED {
        return Ok(());
    }
    if read_asset(t.asset, &t.config.collection).is_err() {
        t.booster.status = S_VOID;
        return Ok(());
    }
    let Some(tier) = draw_tier(t.stock, randomness) else {
        t.booster.status = S_VOID;
        return Ok(());
    };
    let seeds: &[&[&[u8]]] = &[&[SEED_AUTHORITY, &[t.config.authority_bump]]];
    update_uri(
        t.mpl_core_program,
        t.asset,
        t.collection,
        t.authority,
        t.authority,
        t.system_program,
        &uri_of(&t.config.booster_uri_base, tier as u16),
        seeds,
    )?;
    t.booster.tier = tier;
    t.booster.status = S_REVEALED;
    t.config.revealed = t.config.revealed.saturating_add(1);
    Ok(())
}

#[derive(Accounts)]
pub struct OnReveal<'info> {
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
    #[account(mut, seeds = [SEED_CONFIG], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,
    /// CHECK: must be the booster's NFT.
    #[account(mut, address = booster.asset)]
    pub asset: UncheckedAccount<'info>,
    /// CHECK: must be the collection.
    #[account(address = config.collection)]
    pub collection: UncheckedAccount<'info>,
    /// CHECK: the program's authority PDA (update delegate of the collection).
    #[account(mut, seeds = [SEED_AUTHORITY], bump = config.authority_bump)]
    pub authority: UncheckedAccount<'info>,
    /// CHECK: Metaplex Core.
    #[account(address = MPL_CORE)]
    pub mpl_core_program: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

pub fn handle_on_reveal(ctx: Context<OnReveal>) -> Result<()> {
    let a = ctx.accounts;
    require!(*a.request.seed() == vrf_seed(TAG_REVEAL, &a.booster.asset), OrchardError::WrongRequest);
    let randomness = a.request.fulfilled().ok_or(OrchardError::NotFulfilled)?.randomness;
    apply_reveal(
        RevealTargets {
            booster: &mut a.booster,
            stock: &mut a.stock,
            config: &mut a.config,
            asset: &a.asset.to_account_info(),
            collection: &a.collection.to_account_info(),
            authority: &a.authority.to_account_info(),
            mpl_core_program: &a.mpl_core_program.to_account_info(),
            system_program: &a.system_program.to_account_info(),
        },
        &randomness,
    )
}

/// Anyone can finish a reveal from ORAO's fulfilled randomness if the callback never ran — the same
/// randomness, so the same tier: no re-draw is possible.
#[derive(Accounts)]
pub struct SettleReveal<'info> {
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
    #[account(mut, seeds = [SEED_CONFIG], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,
    /// CHECK: must be the booster's NFT.
    #[account(mut, address = booster.asset)]
    pub asset: UncheckedAccount<'info>,
    /// CHECK: must be the collection.
    #[account(address = config.collection)]
    pub collection: UncheckedAccount<'info>,
    /// CHECK: the program's authority PDA.
    #[account(mut, seeds = [SEED_AUTHORITY], bump = config.authority_bump)]
    pub authority: UncheckedAccount<'info>,
    /// CHECK: Metaplex Core.
    #[account(address = MPL_CORE)]
    pub mpl_core_program: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

pub fn handle_settle_reveal(ctx: Context<SettleReveal>) -> Result<()> {
    let a = ctx.accounts;
    require!(*a.request.seed() == vrf_seed(TAG_REVEAL, &a.booster.asset), OrchardError::WrongRequest);
    let randomness = a.request.fulfilled().ok_or(OrchardError::NotFulfilled)?.randomness;
    apply_reveal(
        RevealTargets {
            booster: &mut a.booster,
            stock: &mut a.stock,
            config: &mut a.config,
            asset: &a.asset.to_account_info(),
            collection: &a.collection.to_account_info(),
            authority: &a.authority.to_account_info(),
            mpl_core_program: &a.mpl_core_program.to_account_info(),
            system_program: &a.system_program.to_account_info(),
        },
        &randomness,
    )
}

//! Claim: the owner burns the cards they want printed, pays the delivery from the on-chain table (SOL,
//! $BOME or USDC) to the treasury — or nothing when the order was paid by card first (`prepaid`) — and
//! gets one « Claimed » certificate per card, all in ONE transaction. The shipping address never goes
//! on chain: the order page links it to this transaction through `order_ref`.
//! remaining_accounts = pairs (card NFT, certificate address), the certificate at PDA ["cert", card].
use anchor_lang::prelude::*;
use anchor_lang::solana_program::{instruction::{AccountMeta, Instruction}, program::invoke};
use anchor_lang::system_program;

use crate::constants::*;
use crate::mplcore::{burn_v1, create_v2, MPL_CORE};
use crate::error::OrchardError;
use crate::logic::*;
use crate::state::*;

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct ClaimArgs {
    /// 0 US · 1 EU · 2 rest of the world.
    pub zone: u8,
    /// 0 SOL · 1 $BOME · 2 USDC (ignored when prepaid).
    pub coin: u8,
    /// The order was paid by card / Apple Pay before (store checkout): no payment in this transaction.
    pub prepaid: bool,
    /// The order's reference on cc0.company (no personal data — a random id).
    pub order_ref: [u8; 16],
}

#[event]
pub struct Claimed {
    pub owner: Pubkey,
    pub cards: u8,
    pub zone: u8,
    pub coin: u8,
    pub amount: u64,
    pub prepaid: bool,
    pub order_ref: [u8; 16],
}

#[derive(Accounts)]
pub struct Claim<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,
    #[account(seeds = [SEED_CONFIG], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,
    #[account(seeds = [SEED_NAMES], bump = names.bump)]
    pub names: Box<Account<'info, Names>>,
    /// CHECK: the cards' collection.
    #[account(mut, address = config.collection)]
    pub collection: UncheckedAccount<'info>,
    /// CHECK: the certificates' collection.
    #[account(mut, address = config.claimed_collection)]
    pub claimed_collection: UncheckedAccount<'info>,
    /// CHECK: the program's authority PDA (update delegate of the certificates' collection).
    #[account(seeds = [SEED_AUTHORITY], bump = config.authority_bump)]
    pub authority: UncheckedAccount<'info>,
    /// CHECK: delivery payments go there (SOL).
    #[account(mut, address = config.treasury)]
    pub treasury: UncheckedAccount<'info>,
    /// CHECK: the owner's token account (paying in $BOME / USDC), checked in the handler.
    #[account(mut)]
    pub owner_token: Option<UncheckedAccount<'info>>,
    /// CHECK: the treasury's token account, checked in the handler.
    #[account(mut)]
    pub treasury_token: Option<UncheckedAccount<'info>>,
    /// CHECK: the coin's mint, checked against the config.
    pub mint: Option<UncheckedAccount<'info>>,
    /// CHECK: SPL Token, checked in the handler.
    pub token_program: Option<UncheckedAccount<'info>>,
    /// CHECK: Metaplex Core.
    #[account(address = MPL_CORE)]
    pub mpl_core_program: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

/// mint (0..32) and owner (32..64) of an SPL token account.
fn token_account_of(info: &AccountInfo, token_program: &Pubkey) -> Result<(Pubkey, Pubkey)> {
    require_keys_eq!(*info.owner, *token_program, OrchardError::WrongAccount);
    let d = info.try_borrow_data()?;
    require!(d.len() >= 64, OrchardError::WrongAccount);
    let mint = Pubkey::new_from_array(d[0..32].try_into().unwrap());
    let owner = Pubkey::new_from_array(d[32..64].try_into().unwrap());
    Ok((mint, owner))
}

pub fn handle_claim<'info>(ctx: Context<'info, Claim<'info>>, args: ClaimArgs) -> Result<()> {
    let a = &ctx.accounts;
    let config = &a.config;
    require!(config.paused & P_CLAIM == 0, OrchardError::Paused);
    let rem = ctx.remaining_accounts;
    require!(!rem.is_empty() && rem.len() % 2 == 0 && rem.len() / 2 <= MAX_CLAIM, OrchardError::TooManyCards);
    let n = rem.len() / 2;
    let owner_key = a.owner.key();
    let authority_seeds: &[&[u8]] = &[SEED_AUTHORITY, &[config.authority_bump]];

    for k in 0..n {
        let card = &rem[2 * k];
        let cert = &rem[2 * k + 1];
        let asset = read_asset(card, &config.collection)?;
        require_keys_eq!(asset.owner, owner_key, OrchardError::NotOwner);
        let idx = card_index(config, &asset.uri).ok_or(OrchardError::NotACard)?;
        let (expected, bump) = Pubkey::find_program_address(&[SEED_CERT, card.key.as_ref()], &crate::ID);
        require_keys_eq!(cert.key(), expected, OrchardError::WrongAccount);

        burn_v1(
            &a.mpl_core_program.to_account_info(),
            card,
            &a.collection.to_account_info(),
            &a.owner.to_account_info(),
            &a.owner.to_account_info(),
            &a.system_program.to_account_info(),
        )?;

        let number = config.card_numbers[idx];
        let cert_seeds: &[&[u8]] = &[SEED_CERT, card.key.as_ref(), &[bump]];
        create_v2(
            &a.mpl_core_program.to_account_info(),
            cert,
            &a.claimed_collection.to_account_info(),
            &a.authority.to_account_info(),
            &a.owner.to_account_info(),
            &a.owner.to_account_info(),
            &a.system_program.to_account_info(),
            &nft_name(&a.names, idx, number, true),
            &uri_of(&config.cert_uri_base, number),
            &[cert_seeds, authority_seeds],
        )?;
    }

    let mut amount = 0u64;
    if !args.prepaid {
        amount = delivery_price(config, args.zone, args.coin, n)?;
        require!(amount != u64::MAX, OrchardError::BadPrice);
        if args.coin == 0 {
            system_program::transfer(
                CpiContext::new(
                    a.system_program.key(),
                    system_program::Transfer { from: a.owner.to_account_info(), to: a.treasury.to_account_info() },
                ),
                amount,
            )?;
        } else {
            let mint = a.mint.as_ref().ok_or(OrchardError::WrongAccount)?;
            let expected_mint = if args.coin == 1 { config.bome_mint } else { config.usdc_mint };
            require_keys_eq!(mint.key(), expected_mint, OrchardError::WrongAccount);
            let token_program = a.token_program.as_ref().ok_or(OrchardError::WrongAccount)?;
            require_keys_eq!(token_program.key(), SPL_TOKEN, OrchardError::WrongAccount);
            let from = a.owner_token.as_ref().ok_or(OrchardError::WrongAccount)?;
            let to = a.treasury_token.as_ref().ok_or(OrchardError::WrongAccount)?;
            let (from_mint, from_owner) = token_account_of(&from.to_account_info(), &token_program.key())?;
            let (to_mint, to_owner) = token_account_of(&to.to_account_info(), &token_program.key())?;
            require!(from_mint == expected_mint && to_mint == expected_mint, OrchardError::WrongAccount);
            require_keys_eq!(from_owner, owner_key, OrchardError::WrongAccount);
            require_keys_eq!(to_owner, config.treasury, OrchardError::WrongAccount);
            let decimals = {
                let d = mint.try_borrow_data()?;
                require!(d.len() > 44, OrchardError::WrongAccount);
                d[44]
            };
            // SPL Token TransferChecked: [12, amount u64 LE, decimals u8].
            let mut data = vec![12u8];
            data.extend_from_slice(&amount.to_le_bytes());
            data.push(decimals);
            let ix = Instruction {
                program_id: token_program.key(),
                accounts: vec![
                    AccountMeta::new(from.key(), false),
                    AccountMeta::new_readonly(mint.key(), false),
                    AccountMeta::new(to.key(), false),
                    AccountMeta::new_readonly(owner_key, true),
                ],
                data,
            };
            invoke(
                &ix,
                &[
                    from.to_account_info(),
                    mint.to_account_info(),
                    to.to_account_info(),
                    a.owner.to_account_info(),
                    token_program.to_account_info(),
                ],
            )?;
        }
    }

    emit!(Claimed {
        owner: owner_key,
        cards: n as u8,
        zone: args.zone,
        coin: args.coin,
        amount,
        prepaid: args.prepaid,
        order_ref: args.order_ref,
    });
    Ok(())
}

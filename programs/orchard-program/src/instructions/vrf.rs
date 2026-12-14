//! The one randomness request every draw uses (ORAO callback VRF, CPI signed by our VrfState PDA).
use anchor_lang::prelude::*;
use anchor_lang::system_program;
use orao_solana_vrf_cb::{cpi, state::client::Callback, RequestParams};

use crate::constants::SEED_VRF;

pub struct VrfAccounts<'a, 'info> {
    pub payer: &'a AccountInfo<'info>,
    pub vrf_program: &'a AccountInfo<'info>,
    pub vrf_state: &'a AccountInfo<'info>,
    pub vrf_state_bump: u8,
    pub client: &'a AccountInfo<'info>,
    pub network_state: &'a AccountInfo<'info>,
    pub treasury: &'a AccountInfo<'info>,
    pub request: &'a AccountInfo<'info>,
    pub system_program: &'a AccountInfo<'info>,
}

/// Tops up ORAO's client account from the payer (fee + request rent), then requests randomness with
/// `seed` and a request-level `callback`. `writable` = arbitrary accounts the callback may write
/// (ORAO only lets a callback write an account that the request itself was given as writable).
pub fn request<'a, 'info>(a: VrfAccounts<'a, 'info>, topup: u64, seed: [u8; 32], callback: Callback, writable: Vec<AccountInfo<'info>>) -> Result<()> {
    if topup > 0 {
        system_program::transfer(
            CpiContext::new(
                a.system_program.key(),
                system_program::Transfer { from: a.payer.clone(), to: a.client.clone() },
            ),
            topup,
        )?;
    }
    let mut accounts = cpi::accounts::Request {
        payer: a.payer.clone(),
        state: a.vrf_state.clone(),
        client: a.client.clone(),
        network_state: a.network_state.clone(),
        treasury: a.treasury.clone(),
        request: a.request.clone(),
        system_program: a.system_program.clone(),
    };
    accounts.state.is_signer = true;
    let seeds: &[&[&[u8]]] = &[&[SEED_VRF, &[a.vrf_state_bump]]];
    let ctx = CpiContext::new(a.vrf_program.key(), accounts).with_signer(seeds).with_remaining_accounts(writable);
    cpi::request(ctx, RequestParams::new(seed).with_callback(Some(callback)))?;
    Ok(())
}

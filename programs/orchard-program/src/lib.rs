//! ORCHARD — the SMOL CARDS booster program (codename until launch). Spec:
//! smolcards-physical/SPEC_onchain_smolcards.md. No private key of ours acts here: the program's
//! authority is a PDA, the randomness comes from ORAO's VRF, every user action is signed by the user.
pub mod constants;
pub mod mplcore;
pub mod error;
pub mod instructions;
pub mod logic;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;
pub use state::*;

declare_id!("GfcuXqwWuMTPg4pjAEHyBwrrCTV4XsJ4bQeXvy1ZxLat");

// Public security contact + source, read by explorers and wallet scanners (2026-12-14).
#[cfg(not(feature = "no-entrypoint"))]
solana_security_txt::security_txt! {
    name: "Smol Cards by CC0 Company",
    project_url: "https://cc0.company/cards",
    contacts: "email:help@cc0.company,link:https://cc0.company/cards",
    policy: "https://cc0.company/terms",
    preferred_languages: "en,fr",
    source_code: "https://github.com/cryptomfer/smolcards-program"
}

#[program]
pub mod orchard_program {
    use super::*;

    // ── admin (the deployer's wallet) ──────────────────────────────────────────────────────────
    pub fn initialize(ctx: Context<Initialize>, args: InitArgs) -> Result<()> {
        instructions::admin::handle_initialize(ctx, args)
    }
    pub fn configure(ctx: Context<AdminConfig>, update: ConfigUpdate) -> Result<()> {
        instructions::admin::handle_configure(ctx, update)
    }
    pub fn set_names(ctx: Context<AdminNames>, start: u8, names: Vec<String>) -> Result<()> {
        instructions::admin::handle_set_names(ctx, start, names)
    }
    pub fn set_stock(ctx: Context<AdminStock>, tiers: [u32; 3], cards: Vec<u32>) -> Result<()> {
        instructions::admin::handle_set_stock(ctx, tiers, cards)
    }

    // ── reveal (tier drawn right after the mint) ───────────────────────────────────────────────
    pub fn request_reveal(ctx: Context<RequestReveal>) -> Result<()> {
        instructions::reveal::handle_request_reveal(ctx)
    }
    pub fn on_reveal(ctx: Context<OnReveal>) -> Result<()> {
        instructions::reveal::handle_on_reveal(ctx)
    }
    pub fn settle_reveal(ctx: Context<SettleReveal>) -> Result<()> {
        instructions::reveal::handle_settle_reveal(ctx)
    }

    // ── rip (10 cards drawn at the opening) ────────────────────────────────────────────────────
    pub fn request_rip(ctx: Context<RequestRip>) -> Result<()> {
        instructions::rip::handle_request_rip(ctx)
    }
    pub fn on_rip(ctx: Context<OnRip>) -> Result<()> {
        instructions::rip::handle_on_rip(ctx)
    }
    pub fn settle_rip(ctx: Context<SettleRip>) -> Result<()> {
        instructions::rip::handle_settle_rip(ctx)
    }
    pub fn open_cards<'info>(ctx: Context<'info, OpenCards<'info>>) -> Result<()> {
        instructions::rip::handle_open_cards(ctx)
    }

    // ── claim (printed cards) ──────────────────────────────────────────────────────────────────
    pub fn claim<'info>(ctx: Context<'info, Claim<'info>>, args: ClaimArgs) -> Result<()> {
        instructions::claim::handle_claim(ctx, args)
    }
}

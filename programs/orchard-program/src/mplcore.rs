//! The three Metaplex Core instructions the program uses, encoded by hand (the generated crate pulls
//! in every plugin's serialization and tripled the program's size — owner: « le moins cher possible »).
//! Layouts copied from mpl-core 0.12.1 (`generated/instructions/{create_v2,burn_v1,update_v1}.rs`):
//! an absent optional account is passed as the Core program id, exactly as the generated builders do.
use anchor_lang::prelude::*;
use anchor_lang::solana_program::{
    instruction::{AccountMeta, Instruction},
    program::invoke_signed,
};

pub const MPL_CORE: Pubkey = pubkey!("CoREENxT6tW1HoK8ypY1SxRMZTcVPm7R94rH4PZNhX7d");

const IX_BURN_V1: u8 = 12;
const IX_UPDATE_V1: u8 = 15;
const IX_CREATE_V2: u8 = 20;
const KEY_ASSET_V1: u8 = 1;
const UA_COLLECTION: u8 = 2;

/// What the program reads from a Core asset account.
pub struct CoreAsset {
    pub owner: Pubkey,
    /// Some(collection) when the asset's update authority is a collection.
    pub collection: Option<Pubkey>,
    pub uri: String,
}

fn read_u32(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Parses the base of a Core AssetV1 account: key · owner · update authority · name · uri.
pub fn parse_asset(d: &[u8]) -> Option<CoreAsset> {
    if *d.first()? != KEY_ASSET_V1 {
        return None;
    }
    let owner = Pubkey::new_from_array(d.get(1..33)?.try_into().ok()?);
    let tag = *d.get(33)?;
    let (collection, mut at) = match tag {
        0 => (None, 34),
        1 => (None, 66),
        UA_COLLECTION => (Some(Pubkey::new_from_array(d.get(34..66)?.try_into().ok()?)), 66),
        _ => return None,
    };
    let name_len = read_u32(d, at)?;
    at = at.checked_add(4 + name_len)?;
    let uri_len = read_u32(d, at)?;
    let uri = ::core::str::from_utf8(d.get(at + 4..at + 4 + uri_len)?).ok()?.to_string();
    Some(CoreAsset { owner, collection, uri })
}

fn push_str(data: &mut Vec<u8>, s: &str) {
    data.extend_from_slice(&(s.len() as u32).to_le_bytes());
    data.extend_from_slice(s.as_bytes());
}

/// CreateV2: asset(w,s) · collection(w) · authority(s) · payer(w,s) · owner · update_authority(none) ·
/// system_program · log_wrapper(none); data = [20, AccountState, name, uri, None, None].
#[allow(clippy::too_many_arguments)]
pub fn create_v2<'info>(
    core_program: &AccountInfo<'info>,
    asset: &AccountInfo<'info>,
    collection: &AccountInfo<'info>,
    authority: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    owner: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
    name: &str,
    uri: &str,
    signers: &[&[&[u8]]],
) -> Result<()> {
    let mut data = Vec::with_capacity(16 + name.len() + uri.len());
    data.push(IX_CREATE_V2);
    data.push(0);
    push_str(&mut data, name);
    push_str(&mut data, uri);
    data.push(0);
    data.push(0);
    let ix = Instruction {
        program_id: MPL_CORE,
        accounts: vec![
            AccountMeta::new(asset.key(), true),
            AccountMeta::new(collection.key(), false),
            AccountMeta::new_readonly(authority.key(), true),
            AccountMeta::new(payer.key(), true),
            AccountMeta::new_readonly(owner.key(), false),
            AccountMeta::new_readonly(MPL_CORE, false),
            AccountMeta::new_readonly(system_program.key(), false),
            AccountMeta::new_readonly(MPL_CORE, false),
        ],
        data,
    };
    invoke_signed(
        &ix,
        &[asset.clone(), collection.clone(), authority.clone(), payer.clone(), owner.clone(), system_program.clone(), core_program.clone()],
        signers,
    )?;
    Ok(())
}

/// BurnV1: asset(w) · collection(w) · payer(w,s) · authority(s) · system_program · log_wrapper(none);
/// data = [12, None].
pub fn burn_v1<'info>(
    core_program: &AccountInfo<'info>,
    asset: &AccountInfo<'info>,
    collection: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    authority: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
) -> Result<()> {
    let ix = Instruction {
        program_id: MPL_CORE,
        accounts: vec![
            AccountMeta::new(asset.key(), false),
            AccountMeta::new(collection.key(), false),
            AccountMeta::new(payer.key(), true),
            AccountMeta::new_readonly(authority.key(), true),
            AccountMeta::new_readonly(system_program.key(), false),
            AccountMeta::new_readonly(MPL_CORE, false),
        ],
        data: vec![IX_BURN_V1, 0],
    };
    invoke_signed(
        &ix,
        &[asset.clone(), collection.clone(), payer.clone(), authority.clone(), system_program.clone(), core_program.clone()],
        &[],
    )?;
    Ok(())
}

/// UpdateV1 (uri only): asset(w) · collection · payer(w,s) · authority(s) · system_program ·
/// log_wrapper(none); data = [15, None name, Some uri, None update authority].
#[allow(clippy::too_many_arguments)]
pub fn update_uri<'info>(
    core_program: &AccountInfo<'info>,
    asset: &AccountInfo<'info>,
    collection: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    authority: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
    uri: &str,
    signers: &[&[&[u8]]],
) -> Result<()> {
    let mut data = Vec::with_capacity(8 + uri.len());
    data.push(IX_UPDATE_V1);
    data.push(0);
    data.push(1);
    push_str(&mut data, uri);
    data.push(0);
    let ix = Instruction {
        program_id: MPL_CORE,
        accounts: vec![
            AccountMeta::new(asset.key(), false),
            AccountMeta::new_readonly(collection.key(), false),
            AccountMeta::new(payer.key(), true),
            AccountMeta::new_readonly(authority.key(), true),
            AccountMeta::new_readonly(system_program.key(), false),
            AccountMeta::new_readonly(MPL_CORE, false),
        ],
        data,
    };
    invoke_signed(
        &ix,
        &[asset.clone(), collection.clone(), payer.clone(), authority.clone(), system_program.clone(), core_program.clone()],
        signers,
    )?;
    Ok(())
}

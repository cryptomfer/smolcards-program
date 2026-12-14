//! Pure helpers: the weighted draw, reading a Core NFT, building metadata addresses. No CPI here.
use anchor_lang::prelude::*;

use crate::constants::*;
use crate::mplcore::{parse_asset, CoreAsset, MPL_CORE};
use crate::error::OrchardError;
use crate::state::{Config, Names, Stock};

/// The VRF seed of a booster's reveal / rip: fixed by the booster, so it can be requested once only.
pub fn vrf_seed(tag: &[u8], asset: &Pubkey) -> [u8; 32] {
    solana_sha256_hasher::hashv(&[tag, asset.as_ref()]).to_bytes()
}

/// The i-th 64-bit number drawn from one VRF output (64 bytes), each one independent.
pub fn roll(randomness: &[u8; 64], i: u8) -> u64 {
    let h = solana_sha256_hasher::hashv(&[randomness, &[i]]).to_bytes();
    u64::from_le_bytes([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]])
}

/// Picks an index with probability proportional to its weight. None when every weight is 0.
pub fn pick(weights: impl Iterator<Item = u64> + Clone, r: u64) -> Option<usize> {
    let total: u64 = weights.clone().fold(0u64, |a, w| a.saturating_add(w));
    if total == 0 {
        return None;
    }
    let mut x = r % total;
    for (i, w) in weights.enumerate() {
        if x < w {
            return Some(i);
        }
        x -= w;
    }
    None
}

/// Draws a booster's tier from the tiers left, and takes it out of the stock.
pub fn draw_tier(stock: &mut Stock, randomness: &[u8; 64]) -> Option<u8> {
    let w = [R_RARE, R_LEGENDARY, R_HYPER].map(|t| stock.tier_remaining[t as usize] as u64);
    let i = pick(w.iter().copied(), roll(randomness, 0))?;
    let tier = [R_RARE, R_LEGENDARY, R_HYPER][i];
    stock.tier_remaining[tier as usize] -= 1;
    Some(tier)
}

/// Draws one card of `rarity` from what is left, and takes it out of the stock.
fn draw_card(config: &Config, stock: &mut Stock, rarity: u8, r: u64) -> Option<u8> {
    let n = config.card_count as usize;
    let w = (0..n).map(|i| if config.card_rarity[i] == rarity { stock.card_remaining[i] as u64 } else { 0 });
    let i = pick(w, r)?;
    stock.card_remaining[i] -= 1;
    Some(i as u8)
}

/// Draws a booster's 10 cards: 9 commons then the holo slot inside the booster's tier.
/// All-or-nothing: on a shortage the stock is left untouched and None is returned.
pub fn draw_booster(config: &Config, stock: &mut Stock, tier: u8, randomness: &[u8; 64]) -> Option<[u8; CARDS_PER_BOOSTER]> {
    let before = stock.card_remaining;
    let mut out = [0u8; CARDS_PER_BOOSTER];
    for slot in 0..COMMONS_PER_BOOSTER {
        match draw_card(config, stock, R_COMMON, roll(randomness, slot as u8 + 1)) {
            Some(c) => out[slot] = c,
            None => {
                stock.card_remaining = before;
                return None;
            }
        }
    }
    match draw_card(config, stock, tier, roll(randomness, 100)) {
        Some(c) => out[COMMONS_PER_BOOSTER] = c,
        None => {
            stock.card_remaining = before;
            return None;
        }
    }
    Some(out)
}

/// A Core asset of `collection`, read from its account. Errors when it is not one.
pub fn read_asset(info: &AccountInfo, collection: &Pubkey) -> Result<CoreAsset> {
    require_keys_eq!(*info.owner, MPL_CORE, OrchardError::WrongCollection);
    let data = info.try_borrow_data()?;
    let asset = parse_asset(&data).ok_or(OrchardError::WrongCollection)?;
    require!(asset.collection == Some(*collection), OrchardError::WrongCollection);
    Ok(asset)
}

/// `<base><n>.json`.
pub fn uri_of(base: &str, n: u16) -> String {
    let mut s = String::with_capacity(base.len() + 10);
    s.push_str(base);
    push_number(&mut s, n, 1);
    s.push_str(".json");
    s
}

/// Appends `n` in decimal, left-padded with zeros to `width` digits (no formatting machinery).
pub fn push_number(s: &mut String, n: u16, width: usize) {
    let mut digits = [0u8; 5];
    let mut len = 0;
    let mut v = n;
    loop {
        digits[len] = b'0' + (v % 10) as u8;
        len += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for _ in len..width {
        s.push('0');
    }
    for i in (0..len).rev() {
        s.push(digits[i] as char);
    }
}

/// The card index of a card NFT, from its metadata address. None when it is not one of our cards.
pub fn card_index(config: &Config, uri: &str) -> Option<usize> {
    let rest = uri.strip_prefix(config.card_uri_base.as_str())?;
    let num = rest.strip_suffix(".json")?;
    if num.is_empty() || num.len() > 4 || !num.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u16 = num.parse().ok()?;
    (0..config.card_count as usize).find(|&i| config.card_numbers[i] == n)
}

/// A card's name, from its fixed slot.
pub fn card_name(names: &Names, i: usize) -> String {
    let slot = &names.bytes[i * MAX_NAME..(i + 1) * MAX_NAME];
    let end = slot.iter().position(|&b| b == 0).unwrap_or(MAX_NAME);
    String::from_utf8_lossy(&slot[..end]).into_owned()
}

/// A card or certificate name: « <card name> 007 » (+ « Claimed »), SPONGESMOL keeps « 420 ».
pub fn nft_name(names: &Names, i: usize, number: u16, claimed: bool) -> String {
    let mut s = card_name(names, i);
    s.push(' ');
    push_number(&mut s, number, 3);
    if claimed {
        s.push_str(" Claimed");
    }
    s
}

/// A delivery price, in the coin's base units: base for one card + per extra card.
pub fn delivery_price(config: &Config, zone: u8, coin: u8, cards: usize) -> Result<u64> {
    require!((zone as usize) < ZONES && (coin as usize) < COINS && cards >= 1, OrchardError::BadPrice);
    let k = zone as usize * COINS + coin as usize;
    let extra = (cards as u64 - 1).checked_mul(config.ship_per_card[k]).ok_or(OrchardError::Overflow)?;
    config.ship_base[k].checked_add(extra).ok_or(error!(OrchardError::Overflow))
}

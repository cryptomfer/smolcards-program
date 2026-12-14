use anchor_lang::prelude::*;

#[error_code]
pub enum OrchardError {
    #[msg("Only the admin can do this")]
    NotAdmin,
    #[msg("This action is paused")]
    Paused,
    #[msg("The stock can only change before the first reveal")]
    StockLocked,
    #[msg("The quantities do not add up (tiers, holo cards, commons)")]
    BadStock,
    #[msg("Bad card table")]
    BadCards,
    #[msg("Text too long")]
    TooLong,
    #[msg("Not an asset of the collection")]
    WrongCollection,
    #[msg("This NFT is not a sealed booster")]
    NotABooster,
    #[msg("This NFT is not a card")]
    NotACard,
    #[msg("This wallet does not hold it")]
    NotOwner,
    #[msg("The booster is not at that step")]
    WrongStep,
    #[msg("The randomness request does not belong to this booster")]
    WrongRequest,
    #[msg("The randomness is not delivered yet")]
    NotFulfilled,
    #[msg("Wrong account")]
    WrongAccount,
    #[msg("Too many cards in one claim")]
    TooManyCards,
    #[msg("Unknown delivery zone or coin")]
    BadPrice,
    #[msg("Arithmetic overflow")]
    Overflow,
}

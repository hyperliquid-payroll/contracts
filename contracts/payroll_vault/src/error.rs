use soroban_sdk::contracterror;

/// Contract-level error codes returned to callers instead of panicking with
/// string literals, so client SDKs and the indexer can match on stable codes.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    AlreadyEmployer = 3,
    NotEmployer = 4,
    AlreadyEmployee = 5,
    NotEmployee = 6,
    InvalidAmount = 7,
    InsufficientEmployerBalance = 8,
    NotAdmin = 9,
    ContractPaused = 10,
    InvalidFeeBps = 11,
    NoYieldPoolConfigured = 12,
    InsufficientYieldShares = 13,
}

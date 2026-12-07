use soroban_sdk::contracttype;

/// An employer's treasury account: funds deposited but not yet streamed
/// out to employees. This balance is what later gets routed into a yield
/// adapter (Blend, tokenized T-bills, ...) instead of sitting idle.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Employer {
    /// Idle balance, immediately available to stream to employees.
    pub balance: i128,
    /// This employer's shares in the configured yield pool, representing
    /// their portion of the treasury currently earning yield instead of
    /// sitting idle.
    pub yield_shares: i128,
}

/// A worker streaming a salary from a single employer at a fixed rate
/// (stroops of the deposit token per second), paid out of the employer's
/// treasury balance on claim.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Employee {
    pub employer: soroban_sdk::Address,
    pub rate_per_second: i128,
    pub last_claim_time: u64,
}

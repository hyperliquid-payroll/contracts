//! Generic client interface for a yield source the vault can allocate
//! idle treasury into. treasury_pool implements this today; a Blend
//! adapter can implement the same three calls later without payroll_vault
//! changing at all.
use soroban_sdk::{contractclient, Address, Env};

#[contractclient(name = "YieldPoolClient")]
#[allow(dead_code)] // only used to generate YieldPoolClient; never implemented in this crate
pub trait YieldPoolInterface {
    /// Deposits `amount` from `from` and returns shares minted.
    fn deposit(env: Env, from: Address, amount: i128) -> i128;
    /// Burns `shares` held by `from` and returns the value paid out.
    fn withdraw(env: Env, from: Address, shares: i128) -> i128;
    /// Current underlying value redeemable by `of`.
    fn value(env: Env, of: Address) -> i128;
}

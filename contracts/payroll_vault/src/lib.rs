//! Streaming payroll vault: deposits, per-ledger yield accrual, path-payment withdrawal hooks.
#![no_std]
use soroban_sdk::{contract, contractimpl, contracttype, Address, Env};

mod error;
use error::Error;

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    Initialized,
}

#[contract]
pub struct PayrollVaultContract;

#[contractimpl]
impl PayrollVaultContract {
    /// One-time setup. Sets the contract admin.
    pub fn initialize(env: Env, admin: Address) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Initialized) {
            return Err(Error::AlreadyInitialized);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Initialized, &true);
        Ok(())
    }

    /// Returns the configured admin address.
    pub fn admin(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)
    }

    // TODO: core logic for autonomous cross-border treasury & yield-streaming protocol goes here:
    // Streaming payroll vault: deposits, per-ledger yield accrual, path-payment withdrawal hooks.
}

mod test;

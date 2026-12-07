//! Streaming payroll vault: deposits, per-ledger yield accrual, path-payment withdrawal hooks.
#![no_std]
use soroban_sdk::{contract, contractimpl, Address, Env};

mod error;
mod storage;
use error::Error;
use storage::{bump_instance, DataKey};

#[contract]
pub struct PayrollVaultContract;

#[contractimpl]
impl PayrollVaultContract {
    /// One-time setup. Sets the contract admin and the deposit/payout asset.
    pub fn initialize(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Initialized) {
            return Err(Error::AlreadyInitialized);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage().instance().set(&DataKey::Initialized, &true);
        bump_instance(&env);
        Ok(())
    }

    /// Returns the configured admin address.
    pub fn admin(env: Env) -> Result<Address, Error> {
        bump_instance(&env);
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)
    }

    /// Returns the configured deposit/payout token address.
    pub fn token(env: Env) -> Result<Address, Error> {
        bump_instance(&env);
        env.storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)
    }

    // TODO: core logic for autonomous cross-border treasury & yield-streaming protocol goes here:
    // Streaming payroll vault: deposits, per-ledger yield accrual, path-payment withdrawal hooks.
}

mod test;

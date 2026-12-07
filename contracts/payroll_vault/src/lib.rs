//! Streaming payroll vault: deposits, per-ledger yield accrual, path-payment withdrawal hooks.
#![no_std]
use soroban_sdk::{contract, contractimpl, contractmeta, Address, Env, Vec};

contractmeta!(
    key = "Description",
    val = "Hyper-Liquid Payroll: employer treasury, streaming employee salaries, protocol fee, and yield allocation"
);

mod accrual;
mod admin;
mod allocation;
mod claim;
mod employee;
mod employer;
mod error;
mod events;
mod fee;
mod storage;
mod types;
mod yield_pool;

use error::Error;
use storage::{bump_instance, DataKey};
use types::Employee;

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

    /// Registers `employer` with an empty treasury balance.
    pub fn register_employer(env: Env, employer: Address) -> Result<(), Error> {
        employer::register_employer(&env, &employer)
    }

    /// Deposits `amount` of the configured token from `employer` into their
    /// treasury balance.
    pub fn deposit(env: Env, employer: Address, amount: i128) -> Result<(), Error> {
        employer::deposit(&env, &employer, amount)
    }

    /// Returns `employer`'s undistributed treasury balance.
    pub fn employer_balance(env: Env, employer: Address) -> Result<i128, Error> {
        employer::balance(&env, &employer)
    }

    /// Registers `employee` to stream `rate_per_second` out of `employer`'s
    /// treasury balance, starting now.
    pub fn register_employee(
        env: Env,
        employer: Address,
        employee: Address,
        rate_per_second: i128,
    ) -> Result<(), Error> {
        employee::register_employee(&env, &employer, &employee, rate_per_second)
    }

    /// Registers several employees for `employer` in one call. Fails
    /// atomically: an invalid entry registers none of the batch.
    pub fn batch_register_employees(
        env: Env,
        employer: Address,
        entries: Vec<(Address, i128)>,
    ) -> Result<(), Error> {
        employee::batch_register_employees(&env, &employer, entries)
    }

    /// Returns `employee`'s stream configuration.
    pub fn employee_info(env: Env, employee: Address) -> Result<Employee, Error> {
        employee::info(&env, &employee)
    }

    /// Lists `employer`'s active employee addresses. Maintained on-chain
    /// alongside the off-chain indexer so discovery doesn't depend
    /// solely on it.
    pub fn list_employees(env: Env, employer: Address) -> Vec<Address> {
        employee::list_for_employer(&env, &employer)
    }

    /// Changes `employee`'s rate_per_second. Pays out whatever accrued
    /// at the old rate first, so the new rate only applies going forward.
    pub fn update_employee_rate(
        env: Env,
        employer: Address,
        employee: Address,
        new_rate_per_second: i128,
    ) -> Result<(), Error> {
        employee::update_employee_rate(&env, &employer, &employee, new_rate_per_second)
    }

    /// Ends `employee`'s stream. Callable by the employer or the employee.
    pub fn remove_employee(env: Env, caller: Address, employee: Address) -> Result<(), Error> {
        employee::remove_employee(&env, &caller, &employee)
    }

    /// Amount `employee` could claim right now without changing any state.
    pub fn claimable(env: Env, employee: Address) -> Result<i128, Error> {
        claim::claimable(&env, &employee)
    }

    /// Settles `employee`'s accrued salary out of their employer's treasury
    /// balance and transfers it to them. Returns the amount paid out.
    pub fn claim(env: Env, employee: Address) -> Result<i128, Error> {
        claim::claim(&env, &employee)
    }

    /// Pauses/unpauses deposits and claims. Admin-only. Registration and
    /// balance queries remain available while paused.
    pub fn set_paused(env: Env, paused: bool) -> Result<(), Error> {
        admin::set_paused(&env, paused)
    }

    pub fn is_paused(env: Env) -> bool {
        admin::is_paused(&env)
    }

    /// Hands admin control to `new_admin`. Requires the current admin's auth.
    pub fn transfer_admin(env: Env, new_admin: Address) -> Result<(), Error> {
        admin::transfer_admin(&env, &new_admin)
    }

    /// Sets the protocol fee charged on claims, in basis points (0-10000).
    /// Admin-only.
    pub fn set_fee_bps(env: Env, bps: i128) -> Result<(), Error> {
        fee::set_fee_bps(&env, bps)
    }

    pub fn fee_bps(env: Env) -> i128 {
        fee::fee_bps(&env)
    }

    /// Fee revenue collected but not yet withdrawn by the admin.
    pub fn fees_accrued(env: Env) -> i128 {
        fee::fees_accrued(&env)
    }

    /// Pays out accrued fee revenue to `to` and resets the accumulator.
    /// Admin-only. Returns the amount withdrawn.
    pub fn withdraw_fees(env: Env, to: Address) -> Result<i128, Error> {
        fee::withdraw_fees(&env, &to)
    }

    /// Configures the yield pool allocate_to_yield/divest_from_yield route
    /// through. Admin-only.
    pub fn set_yield_pool(env: Env, pool: Address) -> Result<(), Error> {
        admin::set_yield_pool(&env, &pool)
    }

    pub fn yield_pool(env: Env) -> Result<Address, Error> {
        admin::yield_pool(&env)
    }

    /// Moves `amount` out of `employer`'s idle balance into the
    /// configured yield pool. Returns shares minted.
    pub fn allocate_to_yield(env: Env, employer: Address, amount: i128) -> Result<i128, Error> {
        allocation::allocate_to_yield(&env, &employer, amount)
    }

    /// Redeems `shares` of `employer`'s yield-pool position back into
    /// their idle balance. Returns the amount redeemed.
    pub fn divest_from_yield(env: Env, employer: Address, shares: i128) -> Result<i128, Error> {
        allocation::divest_from_yield(&env, &employer, shares)
    }

    /// Current underlying value of `employer`'s yield-pool position.
    pub fn employer_yield_value(env: Env, employer: Address) -> Result<i128, Error> {
        allocation::yield_value(&env, &employer)
    }
}

mod test;
mod test_integration;
mod test_yield_integration;

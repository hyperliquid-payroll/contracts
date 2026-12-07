//! Fixed-APR tokenized T-bill style yield pool.
//!
//! Stands in for a Blend lending-pool integration: payroll_vault deposits
//! idle treasury balance here and gets shares back; the pool's NAV grows
//! at a fixed annualized rate. A future Blend adapter can implement the
//! same deposit/withdraw/value interface so payroll_vault doesn't need to
//! change to switch yield sources.
#![no_std]
use soroban_sdk::{contract, contractimpl, contractmeta, contracttype, token, Address, Env};

contractmeta!(
    key = "Description",
    val = "Fixed-APR tokenized T-bill style yield pool - reference yield source for payroll_vault"
);

mod accrual;
mod error;
use error::Error;

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Initialized,
    Token,
    AprBps,
    TotalValue,
    TotalShares,
    LastAccrualTime,
    Shares(Address),
}

const INSTANCE_BUMP_LOW: u32 = 17_280;
const INSTANCE_BUMP_HIGH: u32 = 535_680;
const PERSISTENT_BUMP_LOW: u32 = 17_280;
const PERSISTENT_BUMP_HIGH: u32 = 138_240;

fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_BUMP_LOW, INSTANCE_BUMP_HIGH);
}

fn bump_shares(env: &Env, key: &DataKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, PERSISTENT_BUMP_LOW, PERSISTENT_BUMP_HIGH);
}

#[contract]
pub struct TreasuryPoolContract;

#[contractimpl]
impl TreasuryPoolContract {
    pub fn initialize(
        env: Env,
        admin: Address,
        token: Address,
        apr_bps: i128,
    ) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Initialized) {
            return Err(Error::AlreadyInitialized);
        }
        if !(0..=accrual::BPS_DENOMINATOR).contains(&apr_bps) {
            return Err(Error::InvalidAprBps);
        }
        admin.require_auth();

        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage().instance().set(&DataKey::AprBps, &apr_bps);
        env.storage().instance().set(&DataKey::TotalValue, &0i128);
        env.storage().instance().set(&DataKey::TotalShares, &0i128);
        env.storage()
            .instance()
            .set(&DataKey::LastAccrualTime, &env.ledger().timestamp());
        env.storage().instance().set(&DataKey::Initialized, &true);
        bump_instance(&env);
        Ok(())
    }

    pub fn admin(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)
    }

    pub fn apr_bps(env: Env) -> i128 {
        env.storage().instance().get(&DataKey::AprBps).unwrap_or(0)
    }

    /// Admin-only: re-rates the pool going forward. Accrues at the old
    /// rate up to now before switching.
    pub fn set_apr_bps(env: Env, apr_bps: i128) -> Result<(), Error> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)?;
        admin.require_auth();
        if !(0..=accrual::BPS_DENOMINATOR).contains(&apr_bps) {
            return Err(Error::InvalidAprBps);
        }
        Self::accrue_total_value(&env)?;
        env.storage().instance().set(&DataKey::AprBps, &apr_bps);
        bump_instance(&env);
        Ok(())
    }

    /// Total pool value (principal + accrued yield), after bringing
    /// accrual up to the current ledger time.
    pub fn total_value(env: Env) -> Result<i128, Error> {
        Self::accrue_total_value(&env)
    }

    pub fn total_shares(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0)
    }

    /// Underlying value currently redeemable by `of`.
    pub fn value(env: Env, of: Address) -> Result<i128, Error> {
        let total_value = Self::accrue_total_value(&env)?;
        let total_shares: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0);
        let shares = Self::shares_of(&env, &of);
        Ok(accrual::value_for_shares(shares, total_value, total_shares))
    }

    pub fn shares(env: Env, of: Address) -> i128 {
        Self::shares_of(&env, &of)
    }

    /// Deposits `amount` of the pool's token from `from` and mints shares
    /// proportional to the pool's current NAV. Returns shares minted.
    pub fn deposit(env: Env, from: Address, amount: i128) -> Result<i128, Error> {
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        from.require_auth();

        let total_value = Self::accrue_total_value(&env)?;
        let total_shares: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0);
        let minted = accrual::shares_for_deposit(amount, total_value, total_shares);

        // Pulled via transfer_from (not transfer): `from` authorized this
        // deposit call directly, but the token transfer itself is a
        // second hop (pool -> token contract) that `from`'s auth doesn't
        // structurally cover. `from` must have approved this contract as
        // spender first; this contract then pulls as the spender, which
        // it can self-authorize since it's the direct caller here.
        let token_id: Address = env
            .storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)?;
        token::Client::new(&env, &token_id).transfer_from(
            &env.current_contract_address(),
            &from,
            &env.current_contract_address(),
            &amount,
        );

        let existing = Self::shares_of(&env, &from);
        env.storage()
            .instance()
            .set(&DataKey::TotalValue, &(total_value + amount));
        env.storage()
            .instance()
            .set(&DataKey::TotalShares, &(total_shares + minted));
        let key = DataKey::Shares(from);
        env.storage().persistent().set(&key, &(existing + minted));
        bump_shares(&env, &key);
        bump_instance(&env);
        Ok(minted)
    }

    /// Tops up the pool's real token balance so it can actually pay out
    /// the yield that `total_value` accrues on paper. Without this, NAV
    /// growth is just bookkeeping with nothing backing it; anyone may
    /// fund the reserve (the admin, a protocol treasury, or in production
    /// the actual T-bill redemption desk this pool represents).
    pub fn fund_yield_reserve(env: Env, from: Address, amount: i128) -> Result<(), Error> {
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        from.require_auth();
        let token_id: Address = env
            .storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)?;
        token::Client::new(&env, &token_id).transfer(
            &from,
            &env.current_contract_address(),
            &amount,
        );
        Ok(())
    }

    /// Burns `shares` held by `from` and returns their current underlying
    /// value, transferred back to `from`.
    pub fn withdraw(env: Env, from: Address, shares: i128) -> Result<i128, Error> {
        if shares <= 0 {
            return Err(Error::InvalidAmount);
        }
        from.require_auth();

        let held = Self::shares_of(&env, &from);
        if shares > held {
            return Err(Error::InsufficientShares);
        }

        let total_value = Self::accrue_total_value(&env)?;
        let total_shares: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0);
        let amount = accrual::value_for_shares(shares, total_value, total_shares);

        let token_id: Address = env
            .storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)?;
        token::Client::new(&env, &token_id).transfer(
            &env.current_contract_address(),
            &from,
            &amount,
        );

        env.storage()
            .instance()
            .set(&DataKey::TotalValue, &(total_value - amount));
        env.storage()
            .instance()
            .set(&DataKey::TotalShares, &(total_shares - shares));
        let key = DataKey::Shares(from);
        env.storage().persistent().set(&key, &(held - shares));
        bump_shares(&env, &key);
        bump_instance(&env);
        Ok(amount)
    }

    fn accrue_total_value(env: &Env) -> Result<i128, Error> {
        let total_value: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalValue)
            .ok_or(Error::NotInitialized)?;
        let apr_bps: i128 = env.storage().instance().get(&DataKey::AprBps).unwrap_or(0);
        let last: u64 = env
            .storage()
            .instance()
            .get(&DataKey::LastAccrualTime)
            .unwrap_or(0);
        let now = env.ledger().timestamp();
        let elapsed = now.saturating_sub(last);
        let grown = accrual::accrue(total_value, apr_bps, elapsed);
        if grown != total_value {
            env.storage().instance().set(&DataKey::TotalValue, &grown);
        }
        env.storage()
            .instance()
            .set(&DataKey::LastAccrualTime, &now);
        Ok(grown)
    }

    fn shares_of(env: &Env, of: &Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::Shares(of.clone()))
            .unwrap_or(0)
    }
}

mod test;

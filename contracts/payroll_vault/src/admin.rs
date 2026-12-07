//! Admin-only controls: pausing deposits/claims and admin rotation.
use soroban_sdk::{Address, Env};

use crate::error::Error;
use crate::events;
use crate::storage::{bump_instance, DataKey};

pub(crate) fn require_admin(env: &Env) -> Result<Address, Error> {
    let admin: Address = env
        .storage()
        .instance()
        .get(&DataKey::Admin)
        .ok_or(Error::NotInitialized)?;
    admin.require_auth();
    Ok(admin)
}

pub fn is_paused(env: &Env) -> bool {
    env.storage()
        .instance()
        .get(&DataKey::Paused)
        .unwrap_or(false)
}

/// Returns an error if the contract is paused; call this at the top of any
/// state-mutating entry point that moves funds.
pub fn require_not_paused(env: &Env) -> Result<(), Error> {
    if is_paused(env) {
        return Err(Error::ContractPaused);
    }
    Ok(())
}

pub fn set_paused(env: &Env, paused: bool) -> Result<(), Error> {
    require_admin(env)?;
    env.storage().instance().set(&DataKey::Paused, &paused);
    bump_instance(env);
    events::paused(env, paused);
    Ok(())
}

/// Configures which yield pool allocate_to_yield/divest_from_yield route
/// through. Admin-only; changing it does not move funds already
/// allocated under the previous pool.
pub fn set_yield_pool(env: &Env, pool: &Address) -> Result<(), Error> {
    require_admin(env)?;
    env.storage().instance().set(&DataKey::YieldPool, pool);
    bump_instance(env);
    Ok(())
}

pub fn yield_pool(env: &Env) -> Result<Address, Error> {
    env.storage()
        .instance()
        .get(&DataKey::YieldPool)
        .ok_or(Error::NoYieldPoolConfigured)
}

/// Hands admin control to `new_admin`. Requires the *current* admin's auth.
pub fn transfer_admin(env: &Env, new_admin: &Address) -> Result<(), Error> {
    let old_admin = require_admin(env)?;
    env.storage().instance().set(&DataKey::Admin, new_admin);
    bump_instance(env);
    events::admin_transferred(env, &old_admin, new_admin);
    Ok(())
}

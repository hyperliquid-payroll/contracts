//! Employer treasury: registration and USDC deposits.
use soroban_sdk::{token, Address, Env};

use crate::admin::require_not_paused;
use crate::error::Error;
use crate::events;
use crate::storage::{bump_persistent, DataKey};
use crate::types::Employer;

pub fn register_employer(env: &Env, employer: &Address) -> Result<(), Error> {
    employer.require_auth();
    let key = DataKey::Employer(employer.clone());
    if env.storage().persistent().has(&key) {
        return Err(Error::AlreadyEmployer);
    }
    env.storage().persistent().set(
        &key,
        &Employer {
            balance: 0,
            yield_shares: 0,
        },
    );
    bump_persistent(env, &key);
    events::employer_registered(env, employer);
    Ok(())
}

pub fn deposit(env: &Env, employer: &Address, amount: i128) -> Result<(), Error> {
    require_not_paused(env)?;
    if amount <= 0 {
        return Err(Error::InvalidAmount);
    }
    employer.require_auth();

    let key = DataKey::Employer(employer.clone());
    let mut account: Employer = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotEmployer)?;

    let token_id: Address = env
        .storage()
        .instance()
        .get(&DataKey::Token)
        .ok_or(Error::NotInitialized)?;
    let token_client = token::Client::new(env, &token_id);
    token_client.transfer(employer, &env.current_contract_address(), &amount);

    account.balance += amount;
    env.storage().persistent().set(&key, &account);
    bump_persistent(env, &key);
    events::deposited(env, employer, amount);
    Ok(())
}

pub fn balance(env: &Env, employer: &Address) -> Result<i128, Error> {
    let key = DataKey::Employer(employer.clone());
    let account: Employer = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotEmployer)?;
    bump_persistent(env, &key);
    Ok(account.balance)
}

//! Moves an employer's idle treasury balance into/out of the configured
//! yield pool. Each employer holds their own shares, so one employer's
//! allocation decisions never affect another's payout.
use soroban_sdk::{token, Address, Env};

use crate::admin::{require_not_paused, yield_pool};
use crate::error::Error;
use crate::events;
use crate::storage::{bump_persistent, DataKey};
use crate::types::Employer;
use crate::yield_pool::YieldPoolClient;

/// How many ledgers the vault's one-shot approval to the pool stays live
/// for. The pool pulls funds in the same call, so this just needs to
/// outlive the current transaction, not linger as a standing allowance.
const APPROVAL_LEDGERS: u32 = 10;

fn load(env: &Env, employer: &Address) -> Result<Employer, Error> {
    env.storage()
        .persistent()
        .get(&DataKey::Employer(employer.clone()))
        .ok_or(Error::NotEmployer)
}

fn save(env: &Env, employer: &Address, account: &Employer) {
    let key = DataKey::Employer(employer.clone());
    env.storage().persistent().set(&key, account);
    bump_persistent(env, &key);
}

/// Moves `amount` out of `employer`'s idle balance into the yield pool.
pub fn allocate_to_yield(env: &Env, employer: &Address, amount: i128) -> Result<i128, Error> {
    require_not_paused(env)?;
    if amount <= 0 {
        return Err(Error::InvalidAmount);
    }
    employer.require_auth();

    let mut account = load(env, employer)?;
    if amount > account.balance {
        return Err(Error::InsufficientEmployerBalance);
    }

    let pool = yield_pool(env)?;

    // Approve the pool to pull `amount` on our behalf; it does so within
    // the same call via transfer_from, so a short-lived approval is all
    // that's needed (see APPROVAL_LEDGERS).
    let token_id: Address = env
        .storage()
        .instance()
        .get(&DataKey::Token)
        .ok_or(Error::NotInitialized)?;
    token::Client::new(env, &token_id).approve(
        &env.current_contract_address(),
        &pool,
        &amount,
        &(env.ledger().sequence() + APPROVAL_LEDGERS),
    );

    let client = YieldPoolClient::new(env, &pool);
    let minted = client.deposit(&env.current_contract_address(), &amount);

    account.balance -= amount;
    account.yield_shares += minted;
    save(env, employer, &account);
    bump_total_yield_shares(env, minted);
    events::allocated_to_yield(env, employer, amount, minted);
    Ok(minted)
}

/// Redeems `shares` of `employer`'s yield-pool position back into their
/// idle balance.
pub fn divest_from_yield(env: &Env, employer: &Address, shares: i128) -> Result<i128, Error> {
    require_not_paused(env)?;
    if shares <= 0 {
        return Err(Error::InvalidAmount);
    }
    employer.require_auth();

    let mut account = load(env, employer)?;
    if shares > account.yield_shares {
        return Err(Error::InsufficientYieldShares);
    }

    let pool = yield_pool(env)?;
    let client = YieldPoolClient::new(env, &pool);
    let redeemed = client.withdraw(&env.current_contract_address(), &shares);

    account.yield_shares -= shares;
    account.balance += redeemed;
    save(env, employer, &account);
    bump_total_yield_shares(env, -shares);
    events::divested_from_yield(env, employer, shares, redeemed);
    Ok(redeemed)
}

fn bump_total_yield_shares(env: &Env, delta: i128) {
    let total: i128 = env
        .storage()
        .instance()
        .get(&DataKey::TotalYieldShares)
        .unwrap_or(0);
    env.storage()
        .instance()
        .set(&DataKey::TotalYieldShares, &(total + delta));
}

/// Current underlying value of `employer`'s yield-pool position.
pub fn yield_value(env: &Env, employer: &Address) -> Result<i128, Error> {
    let account = load(env, employer)?;
    if account.yield_shares == 0 {
        return Ok(0);
    }
    let pool = yield_pool(env)?;
    let client = YieldPoolClient::new(env, &pool);
    // The pool tracks share ownership per depositor address, and every
    // employer's allocation is deposited under the vault's own address,
    // so the vault's total pool value must be split proportionally by
    // each employer's share of the vault's total shares in the pool.
    let vault_shares_value = client.value(&env.current_contract_address());
    let total_vault_shares = env
        .storage()
        .instance()
        .get(&DataKey::TotalYieldShares)
        .unwrap_or(0i128);
    if total_vault_shares == 0 {
        return Ok(0);
    }
    // saturating_mul, matching the same guard already applied to
    // fee::split and treasury_pool::accrual for the identical
    // proportional-split overflow risk.
    Ok(account.yield_shares.saturating_mul(vault_shares_value) / total_vault_shares)
}

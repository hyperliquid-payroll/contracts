//! Claim flow: settle an employee's streamed accrual out of their
//! employer's treasury balance.
use soroban_sdk::{token, Address, Env};

use crate::accrual::accrued;
use crate::admin::require_not_paused;
use crate::employee::load_employer;
use crate::error::Error;
use crate::events;
use crate::fee::{accrue_fee, fee_bps, split};
use crate::storage::{bump_persistent, DataKey};
use crate::types::Employee;

/// Read-only: amount currently claimable without mutating any state.
pub fn claimable(env: &Env, employee: &Address) -> Result<i128, Error> {
    let key = DataKey::Employee(employee.clone());
    let record: Employee = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotEmployee)?;
    let employer = load_employer(env, &record.employer)?;
    Ok(accrued(
        env.ledger().timestamp(),
        record.last_claim_time,
        record.rate_per_second,
        employer.balance,
    ))
}

/// Settles accrued salary: debits the employer's treasury, transfers the
/// deposit token to the employee, and advances `last_claim_time`.
pub fn claim(env: &Env, employee: &Address) -> Result<i128, Error> {
    require_not_paused(env)?;
    employee.require_auth();
    settle(env, employee)
}

/// Core settlement, shared by claim() and by update_employee_rate()
/// (which must settle at the old rate before a new rate takes effect, so
/// unclaimed accrual at the old rate isn't lost or back-applied). Sending
/// an employee their own owed salary needs no auth from them to receive.
pub(crate) fn settle(env: &Env, employee: &Address) -> Result<i128, Error> {
    let employee_key = DataKey::Employee(employee.clone());
    let mut record: Employee = env
        .storage()
        .persistent()
        .get(&employee_key)
        .ok_or(Error::NotEmployee)?;

    let employer_key = DataKey::Employer(record.employer.clone());
    let mut employer_account = load_employer(env, &record.employer)?;

    let amount = accrued(
        env.ledger().timestamp(),
        record.last_claim_time,
        record.rate_per_second,
        employer_account.balance,
    );
    if amount <= 0 {
        return Ok(0);
    }

    employer_account.balance -= amount;
    record.last_claim_time = env.ledger().timestamp();

    let (payout, fee) = split(amount, fee_bps(env));
    accrue_fee(env, fee);

    let token_id: Address = env
        .storage()
        .instance()
        .get(&DataKey::Token)
        .ok_or(Error::NotInitialized)?;
    let token_client = token::Client::new(env, &token_id);
    token_client.transfer(&env.current_contract_address(), employee, &payout);

    env.storage()
        .persistent()
        .set(&employer_key, &employer_account);
    env.storage().persistent().set(&employee_key, &record);
    bump_persistent(env, &employer_key);
    bump_persistent(env, &employee_key);
    events::claimed(env, &record.employer, employee, payout, fee);

    Ok(payout)
}

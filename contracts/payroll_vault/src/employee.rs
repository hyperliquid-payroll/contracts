//! Employee registry: streaming salary setup backed by an employer's treasury.
use soroban_sdk::{Address, Env, Vec};

use crate::admin::require_not_paused;
use crate::error::Error;
use crate::events;
use crate::storage::{bump_persistent, DataKey};
use crate::types::{Employee, Employer};

pub fn register_employee(
    env: &Env,
    employer: &Address,
    employee: &Address,
    rate_per_second: i128,
) -> Result<(), Error> {
    employer.require_auth();
    register_employee_authorized(env, employer, employee, rate_per_second)
}

/// Same as register_employee but assumes the caller already checked
/// `employer`'s auth. Calling employer.require_auth() once per entry in a
/// batch, rather than once overall, trips Soroban's auth-tree matching
/// for repeated identical authorizations in one invocation.
fn register_employee_authorized(
    env: &Env,
    employer: &Address,
    employee: &Address,
    rate_per_second: i128,
) -> Result<(), Error> {
    if rate_per_second <= 0 {
        return Err(Error::InvalidAmount);
    }

    let employer_key = DataKey::Employer(employer.clone());
    if !env.storage().persistent().has(&employer_key) {
        return Err(Error::NotEmployer);
    }

    let employee_key = DataKey::Employee(employee.clone());
    if env.storage().persistent().has(&employee_key) {
        return Err(Error::AlreadyEmployee);
    }

    env.storage().persistent().set(
        &employee_key,
        &Employee {
            employer: employer.clone(),
            rate_per_second,
            last_claim_time: env.ledger().timestamp(),
        },
    );
    bump_persistent(env, &employee_key);
    roster_add(env, employer, employee);
    events::employee_registered(env, employer, employee, rate_per_second);
    Ok(())
}

/// Reads an employer's on-chain employee roster, maintained alongside
/// the Employee records themselves so listing doesn't depend on the
/// off-chain indexer.
pub fn list_for_employer(env: &Env, employer: &Address) -> Vec<Address> {
    let key = DataKey::EmployerEmployees(employer.clone());
    env.storage()
        .persistent()
        .get(&key)
        .unwrap_or(Vec::new(env))
}

fn roster_add(env: &Env, employer: &Address, employee: &Address) {
    let key = DataKey::EmployerEmployees(employer.clone());
    let mut roster = list_for_employer(env, employer);
    if !roster.contains(employee) {
        roster.push_back(employee.clone());
    }
    env.storage().persistent().set(&key, &roster);
    bump_persistent(env, &key);
}

fn roster_remove(env: &Env, employer: &Address, employee: &Address) {
    let key = DataKey::EmployerEmployees(employer.clone());
    let mut roster = list_for_employer(env, employer);
    if let Some(index) = roster.first_index_of(employee) {
        roster.remove(index);
        env.storage().persistent().set(&key, &roster);
        bump_persistent(env, &key);
    }
}

/// Registers several employees for `employer` in one call (one onboarding
/// transaction instead of one per hire). Fails atomically: if any entry is
/// invalid, no employee in the batch is registered.
pub fn batch_register_employees(
    env: &Env,
    employer: &Address,
    entries: Vec<(Address, i128)>,
) -> Result<(), Error> {
    employer.require_auth();
    for (employee, rate_per_second) in entries.iter() {
        register_employee_authorized(env, employer, &employee, rate_per_second)?;
    }
    Ok(())
}

/// Changes `employee`'s rate_per_second going forward. Pays out whatever
/// accrued at the *old* rate first (via claim::settle), so the new rate
/// only ever applies from this point forward - never back-applied to
/// time that already elapsed, and never silently forfeited either.
pub fn update_employee_rate(
    env: &Env,
    employer: &Address,
    employee: &Address,
    new_rate_per_second: i128,
) -> Result<(), Error> {
    require_not_paused(env)?;
    if new_rate_per_second <= 0 {
        return Err(Error::InvalidAmount);
    }
    employer.require_auth();

    let key = DataKey::Employee(employee.clone());
    let record: Employee = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotEmployee)?;
    if record.employer != *employer {
        return Err(Error::NotEmployer);
    }

    crate::claim::settle(env, employee)?;

    // Reload: settle() above persisted an updated last_claim_time.
    let mut record: Employee = env.storage().persistent().get(&key).unwrap();
    record.rate_per_second = new_rate_per_second;
    env.storage().persistent().set(&key, &record);
    bump_persistent(env, &key);
    events::employee_rate_updated(env, employer, employee, new_rate_per_second);
    Ok(())
}

pub fn info(env: &Env, employee: &Address) -> Result<Employee, Error> {
    let key = DataKey::Employee(employee.clone());
    let record: Employee = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotEmployee)?;
    bump_persistent(env, &key);
    Ok(record)
}

/// Removes the employee's stream. Either the employer or the employee
/// themselves may end it; does not touch the employer's remaining balance.
pub fn remove_employee(env: &Env, caller: &Address, employee: &Address) -> Result<(), Error> {
    caller.require_auth();

    let key = DataKey::Employee(employee.clone());
    let record: Employee = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotEmployee)?;

    if *caller != record.employer && *caller != *employee {
        return Err(Error::NotEmployer);
    }

    env.storage().persistent().remove(&key);
    roster_remove(env, &record.employer, employee);
    events::employee_removed(env, employee);
    Ok(())
}

pub(crate) fn load_employer(env: &Env, employer: &Address) -> Result<Employer, Error> {
    let key = DataKey::Employer(employer.clone());
    env.storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotEmployer)
}

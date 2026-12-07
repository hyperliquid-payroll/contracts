//! Employee registry: streaming salary setup backed by an employer's treasury.
use soroban_sdk::{Address, Env};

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
    if rate_per_second <= 0 {
        return Err(Error::InvalidAmount);
    }
    employer.require_auth();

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
    events::employee_registered(env, employer, employee, rate_per_second);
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
    events::employee_removed(env, employee);
    Ok(())
}

pub(crate) fn load_employer(env: &Env, employer: &Address) -> Result<Employer, Error> {
    let key = DataKey::Employer(employer.clone());
    env.storage().persistent().get(&key).ok_or(Error::NotEmployer)
}
